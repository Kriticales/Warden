# Warden — Especificação do produto

> Versão do documento: 1.6 (2026-10-25). Tarefa A1; estrutura de navegação, busca combinada, chaves, Java e publicação revistas na tarefa D2 com as decisões do dono de 01/10/2026 (`docs/design/ESTRUTURA.md`, ADR-0025 a ADR-0029). Funções avançadas de criação, edição e debug acrescentadas na tarefa D4 (pesquisas R5A e R5B, decisões D15 a D26, ADR-0030 a ADR-0038). **Warden 1.2 "Profissional"** acrescentado na tarefa D5 (decisões D27 a D33, ADR-0039 a ADR-0047): seis funções marcadas com a etiqueta **1.2**, construídas depois da v1 (§4). Na tarefa D6, a decisão D5 ficou sem efeito: o desenvolvimento passou para o Windows nativo (ADR-0048). Na tarefa D7 entraram as decisões do dono de 04/10/2026 (D34 a D37: instância pronta para o Prism, aviso de mods só da CurseForge, o que fica em segundo plano e a política da cópia do packwiz; ADR-0049 a ADR-0051), os ajustes dos spikes e a lista de decisões pendentes (§10). No relatório de bugs nº 1 (outubro de 2026) mudaram T08, T09, T12, T14, T15, T21 e T33 (ADR-0061 a ADR-0070), e esse lote virou a **versão 1.1** do app; por isso as seis funções da D5 passaram a se chamar **Warden 1.2 "Profissional"**, com a etiqueta **1.2** (ADR-0071).
> Base: relatórios em `docs/research/` (R1 a R4, R5A em `05-diagnostico-avancado.md` e R5B em `06-criacao-edicao-descoberta.md`) e as decisões do dono registradas em `docs/decisions/`.
> Documentos irmãos: `ARCHITECTURE.md` (como é construído), `QUALITY.md` (padrão obrigatório), `ROADMAP.md` (ordem de construção).

| Versão do documento | Data | O que mudou |
|---|---|---|
| 1.0 | 2026-10-01 | Primeira versão (tarefa A1). |
| 1.1 | 2026-10-01 | Estrutura de navegação, busca combinada, chaves, Java e publicação (tarefa D2). |
| 1.2 | 2026-10-01 | Funções avançadas de criação, edição e debug (tarefa D4). |
| 1.3 | 2026-10-02 | Warden 1.2 "Profissional": segurança dos mods, manutenção, travamento de um jogador, notas e grupos, itens repetidos e desempenho entre versões (tarefa D5; T28 a T33). |
| 1.4 | 2026-10-04 | Desenvolvimento direto no Windows: decisão D5 sem efeito (tarefa D6, ADR-0048). |
| 1.5 | 2026-10-04 | O que as ondas 0 e 1 descobriram (tarefa D7): instância pronta para o Prism (T18, T19), aviso de mods só da CurseForge (T18), configs grandes ou fora de UTF-8 (T12), memória medida com o jogo parado (T13), IA com o Flash-Lite e o selo de origem (T14), estimativa e sinais da busca do culpado (T25), §9 e decisões pendentes do dono (§10). |
| 1.6 | 2026-10-25 | Relatório de bugs nº 1 (T08, T09, T12, T14, T15, T21, T33; ADR-0061 a ADR-0070) e a renumeração: a versão 1.1 do app é esse lote, e o Warden "Profissional" (T28 a T33) passa a ser a 1.2, com a etiqueta "(1.2)" (ADR-0071). |

## Sumário

1. [O que é o Warden](#1-o-que-é-o-warden)
2. [Glossário](#2-glossário)
3. [Conceitos centrais](#3-conceitos-centrais)
4. [Prioridades e escopo](#4-prioridades-e-escopo)
5. [Mapa de telas](#5-mapa-de-telas)
6. [Telas e fluxos](#6-telas-e-fluxos)
7. [Regras que valem para o app inteiro](#7-regras-que-valem-para-o-app-inteiro)
8. [Requisitos não funcionais](#8-requisitos-não-funcionais)
9. [Fora da v1](#9-fora-da-v1)
10. [Decisões do dono](#10-decisões-do-dono)
11. [Rastreabilidade](#11-rastreabilidade)

---

## 1. O que é o Warden

**Em palavras simples:** o Warden é um programa para o seu computador (Windows) que serve para montar modpacks de Minecraft. Com ele você escolhe a versão do Minecraft e o carregador de mods (Forge, NeoForge ou Fabric), descobre e adiciona mods, resource packs e shaders (inclusive trazendo mods de outros modpacks), ajusta as configurações e os scripts, abre o jogo para testar com um clique, entende por que o jogo travou (com regras automáticas, uma busca que acha sozinha o mod culpado e uma IA que conversa com você citando as provas), salva versões do pack com um resumo automático do que mudou, publica as versões finais no GitHub para os jogadores receberem as atualizações sozinhos e exporta só o que importa, inclusive um pacote para servidor.

O pack que o Warden produz é 100% no formato do **packwiz** (o mesmo usado por packs conhecidos como o Fabulously Optimized). Isso quer dizer que o pack não fica "preso" ao Warden: qualquer ferramenta que entende packwiz consegue usá-lo.

Princípios que guiam todas as decisões:

1. **O pack é sagrado.** A pasta do pack só contém o que é do pack. Nada de cópias de segurança, arquivos temporários, logs ou caches dentro dela (lição dos projetos anteriores, R4 §4.1).
2. **Projeto separado do teste.** O jogo de teste roda numa pasta separada (a "instância de teste"). O que você muda durante o jogo só volta para o pack depois que você revisa e aprova.
3. **Funciona de verdade.** Nada é "pronto" sem ter sido provado contra o packwiz real e, no caso do teste, contra o jogo real.
4. **Sem surpresas.** Toda ação que apaga ou substitui algo pede confirmação e pode ser desfeita pelo histórico.
5. **Português do Brasil, linguagem simples.** Termos técnicos só quando ajudam; sempre com explicação.
6. **Privado.** Nenhum dado sai do computador sem você pedir. Logs só vão para a IA numa conversa que você começou e aceitou, sempre sem dados pessoais, e cada coisa enviada fica visível na conversa (ADR-0030).
7. **O pesado só quando você pede.** Servidor local, busca do culpado e perfil de desempenho nunca rodam sozinhos; o ▶ Testar continua fazendo só o teste normal.
8. **Honesto sobre o que verifica** (1.2). A checagem de segurança dos mods confere arquivos e procura sinais conhecidos; não é um antivírus, e a interface diz isso em linguagem simples (ADR-0040).

Uso: pessoal e privado. O Warden nunca será distribuído publicamente (ADR-0004).

## 2. Glossário

Termos como aparecem na interface. A lista completa de termos obrigatórios fica em `QUALITY.md` §8.

| Termo na interface | Significado |
|---|---|
| **Pack** | O seu modpack: a pasta do projeto no formato packwiz. |
| **Mod** | Um arquivo `.jar` que muda o jogo. No pack, normalmente é uma *referência* (um arquivo `.pw.toml` que diz de onde baixar), não o `.jar` em si. |
| **Resource pack** | Pacote de texturas, sons e textos. |
| **Shader** | Pacote de efeitos visuais (exige Iris/Oculus ou similar). |
| **Loader** | O carregador de mods: Forge, NeoForge ou Fabric. |
| **Config** | Arquivo de configuração de um mod ou do jogo (`config/`, `defaultconfigs/`; `options.txt` é pessoal, ver T12). |
| **Instância de teste** | A pasta onde o Minecraft roda quando você clica em "Testar". É separada do pack. |
| **Lado** | Onde um mod precisa estar: "Cliente e servidor", "Só cliente" ou "Só servidor". |
| **Fonte** | De onde vem um item: Modrinth, CurseForge, Link direto ou Arquivo local. |
| **Versão do pack** | Número no formato `MAIOR.MENOR.CORREÇÃO` (ex.: `1.4.2`), chamado SemVer. |
| **Salvar versão** | Registrar o estado atual do pack no histórico, com número de versão e resumo das mudanças. |
| **Diagnóstico** | Verificação automática que procura problemas antes do teste e explica travamentos depois. |
| **Problemas** | Seção do pack com a saúde do pack, o que o diagnóstico encontrou e a lista de travamentos. |
| **Sensor Sculk** | Seção do pack em que você conversa com o **Sculk**, a IA do Warden (Gemini, OpenAI ou Claude, com a sua chave), sobre um problema. O Sculk consulta o pack, os logs e os testes, sempre sem dados pessoais e com cada consulta à vista, e só propõe mudanças: nada muda sem você clicar em **Aplicar**. O ícone ✦ marca tudo o que é IA. |
| **Saúde do pack** | Nota de 0 a 100 com uma faixa (Ótimo, Bom, Atenção, Crítico) que resume os problemas conhecidos e diz o que tirou pontos. Não garante que o pack funciona. |
| **Travamentos** | Lista, em Problemas, dos testes que travaram, agrupados pela causa. |
| **Encontrar o mod culpado** | Busca automática em **rodadas**: o Warden abre o jogo várias vezes com partes do pack, numa cópia separada, até achar o mod (ou a dupla de mods) que causa o problema. |
| **O que este mod altera no jogo** | Raio-x dos mixins de um mod: quais partes do jogo ele altera e quais outros mods alteram o mesmo ponto. |
| **Conversa** | Uma sessão de perguntas e respostas com a IA sobre um problema do pack, guardada no computador. |
| **Proposta** | Mudança sugerida pela IA, mostrada com a diferença exata, que só acontece se você clicar em **Aplicar**. |
| **Perfil do teste** | Conjunto de ajustes do teste com nome (memória, Java, argumentos, como o jogo abre), guardado neste computador. |
| **Servidor local** | Servidor do Minecraft que o Warden abre neste computador só quando você pede (por exemplo, em **Testar como servidor**). Só aceita conexões do próprio computador. |
| **Pacote para servidor** | Arquivo .zip para quem vai rodar o pack num servidor. |
| **Mods iniciais** | Mods sugeridos ao criar um pack (spark, Crash Assistant e, se você quiser, um kit de desempenho). |
| **Kit de desempenho** | Lista curada de mods que deixam o jogo mais leve, por versão e loader, oferecida sempre com a sua confirmação. |
| **Ferramenta do jogador** | Mod que existe para quem joga (spark, Crash Assistant). O Crash Assistant fica fora dos seus testes normais. |
| **Versão final** | Versão salva marcada como pronta para os jogadores. Só versões finais podem ser publicadas. |
| **Publicar versão** | Enviar uma versão final ao GitHub do pack. Quem joga com o link do pack recebe a atualização sozinho. |
| **Link do pack** | Endereço do `pack.toml` publicado no GitHub (`https://raw.githubusercontent.com/<dono>/<repo>/main/pack.toml`), usado pelos jogadores no packwiz-installer-bootstrap. |
| **Instância pronta para o Prism** | Arquivo que o jogador arrasta para o Prism Launcher: o Prism cria a instância e baixa os mods sozinho. Não se atualiza sozinho; cada versão publicada tem o seu (T18, T19). |
| **Segurança dos mods** (1.2) | Conferência de cada arquivo de mod: se ele é igual ao arquivo oficial do Modrinth ou da CurseForge e se tem algum sinal conhecido de programa malicioso. Não é um antivírus. |
| **Confere com o arquivo oficial** (1.2) | O arquivo é exatamente o que a plataforma distribui (mesmo hash). |
| **Sinal de programa malicioso conhecido** (1.2) | Trecho de código igual ao de um caso conhecido de mod com malware (como o fractureiser, de 2023). |
| **Manutenção dos mods** (1.2) | Situação de cada mod na plataforma: removido, arquivado, arquivo removido, sem atualização há muito tempo ou sem versão para o Minecraft mais novo. |
| **Substituto** (1.2) | Mod parecido na mesma plataforma, sugerido com o motivo, para trocar um mod removido ou parado. |
| **Travamento de um jogador** (1.2) | Log ou crash report que um jogador mandou (por link ou arquivo), analisado como um travamento dos seus testes. |
| **Nota** (1.2) | Texto curto num mod dizendo por que ele está no pack. |
| **Grupo** (1.2) | Etiqueta criada por você para juntar mods (Performance, Geração de mundo…). Um mod pode estar em vários grupos. |
| **Itens repetidos entre mods** (1.2) | O mesmo material (cobre, estanho…) adicionado por vários mods, cada um com o próprio item ou minério. É um conselho, não um erro. |
| **Desempenho entre versões** (1.2) | Gráfico com o tempo para abrir e a memória máxima de cada versão salva, só com testes comparáveis. |

## 3. Conceitos centrais

### 3.1 Pack (projeto)

- Uma pasta no disco, por padrão `Documentos\Warden\<nome-do-pack-em-minúsculas-com-hífens>\`, escolhida pelo usuário.
- Contém os arquivos do packwiz (`pack.toml`, `index.toml`, `mods/*.pw.toml` etc.), as configs do pack, os arquivos de controle (`.gitignore`, `.gitattributes`, `.packwizignore`), o `CHANGELOG.md` e a pasta `.warden/` com informações do Warden sobre o pack (identificador e avisos do diagnóstico que você decidiu ignorar). A pasta `.warden/` e o `CHANGELOG.md` **não** entram no pack distribuído (ficam fora do índice do packwiz).
- É um repositório git. O usuário nunca vê git; vê "versões" e "histórico". O histórico de trabalho fica só no computador; o GitHub recebe só as versões publicadas (§3.3, T18).
- Tem exatamente **uma** versão do Minecraft e **um** loader (ou nenhum, para packs vanilla de resource packs/shaders).

### 3.2 Instância de teste

- Uma pasta por pack, em dados do Warden (`%LOCALAPPDATA%\dev.kriticales.warden\instances\<id>\minecraft\`).
- Montada a partir do pack a cada teste: o Warden copia/baixa só o que mudou desde o último teste e remove o que saiu do pack.
- Guarda os mundos de teste (`saves/`), que **nunca** vão para o pack.
- O usuário pode abrir a pasta, editar configs dela (pelo editor do Warden ou por fora) e, ao fim do teste, revisar o que mudou para trazer ao pack.

### 3.3 Versão salva

- Um ponto do histórico com número SemVer, data e changelog.
- Criada só pelo botão "Salvar versão", e só no computador. Mudanças ainda não salvas aparecem como "Alterações não salvas".
- Pode ser marcada como **versão final**. Só versões finais podem ser **publicadas** (T18), e os jogadores recebem só o que foi publicado.
- "Voltar para uma versão" nunca apaga o histórico; o estado anterior fica guardado num ponto de segurança.

### 3.4 Pontos de segurança

- Antes de ações que substituem ou apagam conteúdo do pack, o Warden registra automaticamente o estado atual num ponto de segurança escondido. A lista exata de ações está em ARCHITECTURE §11: voltar versão, limpeza de pack antigo, atualizar todos, remover dois ou mais itens, substituir um item por outro de outra fonte e trazer mudanças do teste que sobrescrevem arquivos do pack. Na P0 o ponto é criado e fica no repositório do pack; a tela para listar e recuperar pontos de segurança é P1 (T17).

## 4. Prioridades e escopo

| Prioridade | Significado |
|---|---|
| **P0** | Obrigatório na v1. Sem isso o Warden não cumpre o objetivo. |
| **P1** | Entra na v1, construído logo depois do P0 correspondente. |
| **1.2** | **Warden 1.2 "Profissional"** (decisão D33): versão nova do app, construída depois da v1 (marco M6 do ROADMAP). Não faz parte da v1 e não atrasa nenhuma tarefa dela. A v1 só deixa os ganchos prontos (ARCHITECTURE §21). Aparece como etiqueta "(1.2)" ao lado do item, do mesmo jeito que "(P1)". |
| **P2** | Depois da v1 e da 1.2. Está descrito para orientar o desenho, mas não é construído agora. |
| **Fora da v1** | Não planejado (§9). |

**Versões do app depois da v1** (ADR-0071): a **1.0.1** consertou o Gemini Flash; a **1.1** é o lote do relatório de bugs nº 1 (consertos de funcionamento, as telas novas do Sensor Sculk, de Problemas, de Configs, de Adicionar ao pack, do diálogo Adicionar itens e de Configurações, e as chaves só no cofre; ROADMAP §13); a **1.2** é o Warden "Profissional" (etiqueta "1.2", marco M6).

Suporte de versões (ADR-0005): **garantido de 1.7.10 até a versão mais nova do Minecraft** desde a primeira versão do app, com Forge (todas as versões, inclusive 1.7.10 e 1.12.2), NeoForge (1.20.1+) e Fabric (1.14+). Versões anteriores a 1.7.10 aparecem com a etiqueta "melhor esforço": podem ser criadas e testadas, mas não fazem parte dos testes automáticos e falhas nelas não bloqueiam entregas.

**Funções avançadas da D4 e prioridade** (decisão D15; R5A §10.1, R5B §9):

| Prioridade | Funções | Telas |
|---|---|---|
| P0 | Índice pacote → mod e config de mixin → mod; assinatura de travamento e lista de Travamentos; higiene dos arquivos do spark, do KubeJS e do ProbeJS; mods iniciais (spark e Crash Assistant) e ferramentas do jogador; RAM do processo e tempo de carregamento em todo teste; consultas do grafo (quem depende, por que está no pack, bibliotecas sem uso); busca em todas as configs; página de descoberta em tela cheia com início, categorias, seleção múltipla e descrição higienizada | T03, T04, T06, T07, T08, T12, T13, T14, T15 |
| P1 | Nota de saúde (Problemas e Meus packs); console agrupado; memória da JVM; busca do culpado (no cliente, modo assistido e com servidor local); IA com ferramentas e conversas; raio-x de mixins (camadas A e B); tempo por mod e perfil de desempenho com spark; grafo desenhado; formulário de configs em camadas, padrão e restaurar, validação de faixa; editor de scripts; perfis do teste com Quick Play; servidor local; teste "como o jogador recebe" pelo link; pacote para servidor; importar; navegar por modpacks; kits de desempenho; galeria, versões e links na pré-visualização; instância pronta para o Prism (D7) | T02, T06, T07, T08, T11, T12, T13, T14, T18, T19, T24, T25, T26, T27 |
| P2 | Ver §9 | — |

**Warden 1.2 "Profissional"** (decisões D27 a D33; ESTRUTURA §14):

| Função | Etiqueta | Telas |
|---|---|---|
| Segurança dos mods: conferência pelo hash oficial e busca de sinais conhecidos de malware, obrigatória antes de publicar | 1.2 | T28 (e T07, T08, T13, T14, T18, T24) |
| Manutenção dos mods: removidos, arquivados, sem atualização, sem versão nova; substitutos | 1.2 | T29 (e T06, T07, T14, T18) |
| Analisar o travamento de um jogador (link ou arquivo), com a versão do pack identificada | 1.2 | T30 (e T14) |
| Notas e grupos de mods, com filtro, agrupamento e notas no resumo da versão | 1.2 | T31 (e T06, T07, T16) |
| Itens repetidos entre mods, com a solução de unificação da versão certa | 1.2 | T32 (e T14) |
| Desempenho entre versões: métricas de cada teste, gráfico por versão e aviso de versão mais pesada | 1.2 | T33 (e T13, T14, T17) |

## 5. Mapa de telas

Estrutura aprovada pelo dono em 01/10/2026 (ADR-0026; detalhes e justificativas em `docs/design/ESTRUTURA.md`; rascunho clicável em `design/estrutura/index.html`).

```
Primeira execução (T01) ──► Meus packs (T02, com a coluna Saúde) ... nível do APP
                               ├── Criar pack (T03, 5 etapas com Mods iniciais; diálogo, D38)
                               ├── Abrir ou importar… (T04, diálogo, D38; importar de outros apps: T24)
                               ├── Configurações (T21), com "Sobre o Warden" (T23)
                               └── [abrir um pack] ──► Pack aberto (T05) ...... nível do PACK
                                     Cabeçalho: ← Meus packs · nome · Editar informações (T11)
                                                · avisos · Salvar versão (T16) · ▶ Testar ▾ (T13)
                                     Menu lateral, sempre aberto (6 seções e a Loja de mods):
                                     ├── Mods (T06): Ver como: Lista · Grafo; (1.2) Agrupar por e
                                     │     filtro Grupo; Grupos do pack (T31)
                                     │     ├── Detalhes do item (T07), com o raio-x de mixins; (1.2) nota e
                                     │     │     grupos, segurança do arquivo, manutenção e substitutos (T29)
                                     │     ├── Adicionar, ou Loja de mods no menu: página de descoberta (T08),
                                     │     │     com Tipo = Modpacks
                                     │     │     └── Dependências e conflitos (T09)
                                     │     └── Atualizações (T10)
                                     ├── Configs (T12): busca em todas as configs; scripts (T26)
                                     ├── Problemas (T14): saúde do pack, problemas, travamentos
                                     │     (1.2) Verificações do pack: Segurança dos mods (T28),
                                     │     Manutenção dos mods (T29), Itens repetidos entre mods (T32);
                                     │     Travamento de um jogador (T30)
                                     ├── ✦ Sensor Sculk (T14): conversas
                                     ├── Histórico (T17), com Publicar versão (T18);
                                     │     (1.2) Desempenho entre versões (T33)
                                     └── Exportar (T19), com Pacote para servidor
                                     Fora do menu:
                                     ├── Teste (T13): etapas, downloads manuais (T20), jogo aberto
                                     │     com faixa de desempenho e console agrupado, e resultado,
                                     │     com "O que mudou durante o teste" (T15) e "Por que travou" (T14)
                                     ├── Busca do culpado (T25): modo da tela do teste
                                     └── ▾ do Testar: ver último teste; outros testes (como o jogador
                                           recebe, como servidor (T27), perfil de desempenho,
                                           encontrar o mod culpado); perfil do teste e ajustes (T11);
                                           instância de teste
Tarefas em andamento (T22): indicador no rodapé de todas as telas, abre uma gaveta.
```

Onde fica cada função nova da D4 e por quê: `docs/design/ESTRUTURA.md` §13 (ADR-0036). Funções da 1.2: ESTRUTURA §14 (ADR-0045).

**Navegação:**
- **Dois níveis que não se misturam.** O nível do app não tem barra lateral: Meus packs é a tela inicial, com Criar pack, Abrir ou importar… e Configurações no topo. Itens de um pack só existem depois de abrir um pack.
- **Dentro do pack**, o cabeçalho fixo sempre mostra qual é o pack e tem "← Meus packs". O menu lateral tem 6 seções, cada uma com ícone, nome e um contador quando faz sentido; a dica do item diz o que tem dentro (ADR-0160). Logo abaixo de Mods fica a **Loja de mods**, atalho para a página de descoberta (T08). O menu fica aberto em todas as telas do pack (ADR-0201). O pack abre em Mods.
- **Testar** não é seção: é o botão principal do cabeçalho, presente em todas as telas do pack.
- **No máximo um nível de navegação visível.** Nenhuma tela tem abas; filtros, origens e modos de exibição usam caixas de seleção. Detalhes abrem em painel lateral e confirmações em diálogo. A página de descoberta (T08) ocupa toda a largura ao lado do menu, que continua aberto (ADR-0201).
- **O raro fica escondido até ser preciso:** menus "▾" e "⋯", "Mais opções" e links discretos no fim das páginas.

## 6. Telas e fluxos

Formato de cada tela: objetivo, conteúdo, ações, estados (vazio, carregando, erro), regras e **critérios de aceite** (CA). Cada CA é verificável por teste automatizado ou por roteiro manual descrito na tarefa.

Convenção dos CA: "Dado / Quando / Então" condensado numa frase. "Mensagem" sempre significa texto em pt-BR do catálogo de i18n.

---

### T01 — Primeira execução (P0)

**Objetivo:** preparar o Warden na primeira vez que ele abre.

**Passos:**
1. Boas-vindas com o aviso legal obrigatório (ADR-0010): "NÃO É UM PRODUTO OFICIAL DO MINECRAFT. NÃO É APROVADO PELA MOJANG OU PELA MICROSOFT NEM ASSOCIADO A ELAS." e "O Warden abre o Minecraft em modo offline só para testar seus packs. Você precisa possuir o Minecraft: Java Edition." Botão "Entendi".
2. Nome do jogador usado nos testes (padrão `Jogador`; regra: 3 a 16 caracteres, só letras sem acento, números e `_`).
3. Pasta onde os packs serão criados (padrão `Documentos\Warden`).
4. Chaves opcionais (CurseForge, Gemini, GitHub), com "Pular, configuro depois". Ficam sempre no cofre do Windows, sem escolha de onde guardar (ADR-0069).

**Regras:** o assistente só aparece se não existir `settings.json`. Pode ser reaberto em Configurações → "Rever boas-vindas". Não tem menu: só o indicador de etapas.

| CA | Critério |
|---|---|
| CA-T01-01 | Com o diretório de configuração vazio, abrir o app mostra a primeira execução; ao concluir, `settings.json` existe e a Lista de packs aparece. |
| CA-T01-02 | O nome `Zé` é recusado com mensagem explicando a regra; `Ze_123` é aceito. |
| CA-T01-03 | Pular as chaves não impede concluir; a busca da CurseForge mostra depois o estado "chave não configurada" (T08). |
| CA-T01-04 | O aviso legal aparece também em "Sobre o Warden" (T23). |

---

### T02 — Lista de packs (P0)

**Objetivo:** ver e abrir os seus packs. É a tela inicial do app ("Meus packs").

**Conteúdo:** uma lista na largura toda da janela, uma linha por pack (pedido do dono de 25/12/2026, ADR-0170), com nome, ícone (se houver), versão do Minecraft, loader e versão, versão do pack, **saúde do pack** (P1: nota e faixa, iguais às de Problemas, T14), data da última alteração, resultado do último teste ("nunca testado", "abriu normalmente", "travou") e quantidade de alterações não salvas.

**Ações:** Abrir; **Criar pack** (T03); **Abrir ou importar…** (T04, e T24 para arquivos de outros apps); **Configurações** (T21), no topo; menu **⋯** de cada pack: Mostrar na pasta, Remover da lista (não apaga arquivos), Apagar pack (P1: move para a Lixeira após digitar o nome do pack).

**Estados:**
- Vazio: "Você ainda não tem packs." com os botões Criar pack e Abrir ou importar…, centralizado na área abaixo do título (D38).
- Pasta sumiu: selo "Pasta não encontrada", o caminho e o motivo, na mesma linha de **Localizar…** (escolher a nova pasta) e **Remover da lista**.
- Pack inválido (`pack.toml` ilegível): linha "Não foi possível ler este pack" com **Ver detalhes** (erro técnico) e **Mostrar na pasta**.

| CA | Critério |
|---|---|
| CA-T02-01 | Com 50 packs registrados, a lista aparece em menos de 1 s (medido em teste de desempenho). |
| CA-T02-02 | Renomear a pasta de um pack por fora faz a linha do pack mostrar "Pasta não encontrada"; "Localizar…" com a nova pasta restaura a linha sem perder o histórico de testes. |
| CA-T02-03 | "Remover da lista" não altera nenhum arquivo no disco (verificado por hash da pasta antes/depois). |
| CA-T02-04 | O contador de alterações não salvas bate com a quantidade de arquivos alterados desde a última versão salva. |
| CA-T02-05 | (P1) A coluna Saúde mostra, para cada pack, a mesma nota e faixa que a seção Problemas do pack (T14); um pack que nunca passou pelo diagnóstico mostra "sem dados", nunca uma nota inventada; abrir a lista não roda o diagnóstico (a nota vem do último cálculo guardado). |

---

### T03 — Criar pack (P0)

**Objetivo:** criar um pack novo, pronto para receber mods.

**Onde:** botão **Criar pack** de Meus packs. O assistente abre num **diálogo** por cima da lista, não numa tela própria (D38): o foco fica preso nele; Esc, ✕, clique fora e **Cancelar** fecham, e, com algo já preenchido, pedem confirmação antes ("Descartar o pack novo?"); ao fechar, o foco volta ao botão que abriu; a etapa alta rola dentro do diálogo, com os botões sempre à vista.

**Passos do assistente** (5 etapas: Nome e pasta · Versão do Minecraft · Loader · Mods iniciais · Resumo):
1. **Nome e pasta:** nome (obrigatório, 1–64 caracteres), autor (padrão: nome configurado), descrição (opcional), pasta de destino (padrão `<pasta dos packs>\<nome-em-minúsculas-com-hífens>`). A pasta precisa não existir ou estar vazia.
2. **Versão do Minecraft:** lista das versões *release*, da mais nova para a mais antiga, ordenada pela ordem oficial da Mojang (nunca por comparação de texto; existem versões como `26.3`). Busca por texto. Versões anteriores a 1.7.10 com etiqueta "melhor esforço". Snapshots não aparecem na v1.
3. **Loader:** NeoForge, Forge, Fabric, Quilt (desabilitado, "ainda não suportado") e "Nenhum (vanilla)", **nesta ordem, do melhor para o pior** (D39). Só aparecem os loaders que existem para a versão escolhida (NeoForge 1.20.1+; Fabric 1.14+; Forge conforme o repositório oficial). O primeiro que existe nessa ordem ganha a etiqueta **Recomendado** e vem **marcado**; sem nenhum, vem marcado "Nenhum (vanilla)". Versão do loader pré-selecionada: Forge a "recomendada" do `promotions_slim.json` (ou a mais recente se não houver recomendada), NeoForge a mais recente estável (sem `-beta`), Fabric a mais recente estável. Lista completa disponível em "Escolher outra versão"; só ali aparece qual versão o Forge indica ("indicada pelo Forge"), sem confundir com o loader recomendado.
4. **Mods iniciais** (ADR-0033; decisão D16): **spark** (mede o que deixa o jogo lento; lado "Cliente e servidor") e **Crash Assistant** (mostra uma janela clara para o jogador quando o jogo trava; o envio de dados ao autor do mod vem desligado; fica fora dos seus testes normais) já vêm **marcados**, cada um com uma frase dizendo para que serve e com a versão que será usada; dá para desmarcar. Em Fabric, o spark traz a Fabric API junto. Em 1.7.10 e 1.12.2, o spark é uma versão antiga da CurseForge, com o aviso "versão antiga, sem atualizações" (sem chave da CurseForge, o item aparece desabilitado com o motivo). Abaixo, **Kit de desempenho** (P1), desmarcado: escolher um kit da faixa mostra os mods que ele traz. Sem internet: a etapa mostra "Não foi possível consultar os mods iniciais agora" e deixa seguir sem eles.
5. **Resumo** e botão **Criar pack**. Depois de criar, o pack abre em Mods com os mods iniciais escolhidos (ou vazio, com **Adicionar mods**). Os mods iniciais entram pelo mesmo caminho de adicionar (T09), num ponto único depois do "Pack criado".

**O que o Warden cria** (sem usar `packwiz init`, que falha com Forge antigo; R3 §1.5.1), além das referências dos mods iniciais escolhidos:
- `pack.toml` (versão inicial `0.1.0`), `index.toml` vazio, já com o índice atualizado pelo packwiz;
- `.gitattributes` com `* -text` (impede o Windows de mudar finais de linha e quebrar os hashes);
- `.packwizignore` e `.gitignore` padrão do Warden (ARCHITECTURE §6.4);
- `.warden/project.toml` (identificador do pack e a lista das ferramentas do jogador, ADR-0033);
- com o Crash Assistant marcado, a config inicial dele com o envio de dados ao autor e o encurtador de links desligados (só as chaves documentadas pelo autor do mod);
- `CHANGELOG.md` com cabeçalho;
- repositório git com um ponto inicial "Pack criado" (não é uma versão salva).

**Estados:** carregando versões (esqueleto de lista); sem internet e sem catálogo em cache: "Não foi possível carregar as versões do Minecraft. Verifique a internet." com **Tentar de novo**; com catálogo em cache: usa o cache e mostra "Lista de versões de <data>".

| CA | Critério |
|---|---|
| CA-T03-01 | Criar um pack Forge 1.7.10 (`10.13.4.1614`) gera `[versions] forge = "10.13.4.1614"` e `minecraft = "1.7.10"`, e `packwiz refresh` roda nele com saída 0 e sem diferença nos arquivos (teste de integração contra o packwiz real). |
| CA-T03-02 | O mesmo vale para Forge 1.12.2, Forge 1.20.1, NeoForge 1.20.1, NeoForge 1.21.1, Fabric 1.20.1, Fabric na versão mais nova e "Nenhum (vanilla)". |
| CA-T03-03 | NeoForge não aparece para 1.19.2; Fabric não aparece para 1.12.2. |
| CA-T03-04 | Destino não vazio é recusado antes de qualquer escrita, com mensagem explicando. |
| CA-T03-05 | Depois de criar, a pasta contém exatamente os arquivos listados acima mais `.git/`; nenhum outro arquivo. |
| CA-T03-06 | Falha no meio da criação (simulada em teste) não deixa pasta parcial: ou o pack completo existe, ou a pasta volta ao estado anterior. |
| CA-T03-07 | Criar um pack Fabric 1.21.1 com os mods iniciais marcados grava `.pw.toml` do spark, da Fabric API e do Crash Assistant, a config inicial do Crash Assistant com o envio ao autor desligado e o Crash Assistant listado como ferramenta do jogador em `.warden/project.toml`; desmarcar os dois cria o pack sem nenhum `.pw.toml` (teste de integração com servidor simulado). |
| CA-T03-08 | Num pack Forge 1.7.10 e num Forge 1.12.2, a etapa Mods iniciais oferece o spark da CurseForge com o aviso "versão antiga, sem atualizações"; sem chave da CurseForge, o item aparece desabilitado com o motivo e a criação continua. |
| CA-T03-09 | Na etapa Loader, os cartões seguem a ordem NeoForge, Forge, Fabric, Quilt, Nenhum, e só o primeiro loader que existe tem a etiqueta "Recomendado" e vem marcado: Forge em 1.7.10, 1.12.2 e 1.19.2; NeoForge em 1.20.1 e 1.21.1; Fabric numa versão em que só ele existe; "Nenhum (vanilla)" marcado, sem etiqueta, quando nenhum existe (D39). |
| CA-T03-10 | Criar pack abre como diálogo por cima de Meus packs; Esc com algo preenchido pede confirmação e "Continuar criando" mantém o que foi preenchido; ao fechar, o foco volta ao botão **Criar pack** (D38). |

---

### T04 — Abrir pack existente (P0)

**Objetivo:** trazer para o Warden um pack packwiz que já existe (por exemplo, criado pelos apps anteriores ou clonado do GitHub).

**Onde:** botão **Abrir ou importar…** de Meus packs (decisão D20). Depois de escolher a pasta, a verificação abre num **diálogo** por cima da lista, como o Criar pack (D38); enquanto o Warden escreve (abrir, limpar), o diálogo não fecha. O Warden reconhece o que foi escolhido pelo conteúdo: pasta com `pack.toml` segue este fluxo; `.mrpack`, zip da CurseForge ou instância do Prism, MultiMC ou do app da CurseForge seguem para **Importar modpack** (T24).

**Fluxo:**
1. Escolher a pasta que contém `pack.toml`.
2. Validações, em ordem:
   - `pack.toml` legível; senão erro com detalhe técnico.
   - Loader suportado: Forge, NeoForge, Fabric ou nenhum. Quilt e LiteLoader: "Este pack usa Quilt, que o Warden ainda não suporta." (não abre). Mais de um loader: não abre, com explicação.
   - Sem `.warden/project.toml`: cria com identificador novo. Identificador já usado por outro pack registrado, com o pack ainda na pasta dele (pasta copiada): gera um novo e avisa. Se a pasta registrada não existe mais, ficou sem o pack ou agora é de outro pack (pack movido ou renomeado), é o mesmo pack: mantém o identificador, os testes e as preferências, passa a usar a pasta nova e avisa.
   - Não é repositório git: cria o repositório e registra o estado atual como ponto inicial "Pack importado".
   - Já é repositório git (por exemplo, feito pelos apps antigos ou clonado): usa a branch atual sem mudar nada; a última versão salva é a tag `vX.Y.Z` mais recente (ARCHITECTURE §11). Repositório com merge/rebase em andamento ou HEAD destacado: abre só para leitura, com explicação.
3. **Verificação de higiene** (P0): procura no `index.toml` e na pasta arquivos que não deveriam estar no pack (`*.bak`, `*.tmp`, `*.log`, `packwiz-installer-bootstrap.jar`, `.packwiz.toml`, `logs/`, `crash-reports/`, `saves/`, caches de mods etc.; lista em ARCHITECTURE §6.4). Se encontrar, mostra "Encontramos N arquivos que não deveriam ir para quem joga o pack" com a lista (caminho, tamanho, motivo) e caixas marcadas, menos as das pastas de mundos (`saves/`) e de capturas de tela (`screenshots/`): elas são arquivos da pessoa, vêm desmarcadas com uma linha que explica, e só saem se ela marcar. **Limpar** cria um ponto de segurança, tira da pasta os marcados (o que o ponto de segurança não guarda vai para a Lixeira do sistema; ADR-0081), adiciona as regras faltantes ao `.packwizignore` e atualiza o índice. **Agora não** abre o pack mesmo assim (o aviso reaparece em Exportar).
4. Arquivos de controle faltando ou diferentes do padrão (`.gitattributes`, `.packwizignore`): oferece adicionar, mostrando a diferença antes. Independentemente da resposta, as linhas obrigatórias que impedem `.warden/` e `CHANGELOG.md` de entrarem no pack são sempre acrescentadas ao `.packwizignore` (ARCHITECTURE §6.4), com aviso.

| CA | Critério |
|---|---|
| CA-T04-01 | Abrir um pack com `config/x.toml.bak`, `packwiz-installer-bootstrap.jar` e `.packwiz.toml` indexados lista os três; "Limpar" remove-os do disco e do `index.toml`, e o `packwiz refresh` seguinte não os reinclui. |
| CA-T04-02 | Abrir um pack Quilt mostra a mensagem de não suportado e não cria `.warden/` nem altera nada na pasta. |
| CA-T04-03 | Abrir uma cópia de um pack já registrado, com o original ainda na pasta dele, gera identificador novo; os dois aparecem na lista com instâncias de teste separadas. |
| CA-T04-04 | "Agora não" não altera nenhum arquivo além de criar `.warden/project.toml`, acrescentar o bloco obrigatório ao `.packwizignore` e criar o repositório git, se faltarem; o `index.toml` seguinte não contém `.warden/` nem `CHANGELOG.md`. |
| CA-T04-05 | Num pack com `kubejs/config/web_server.json`, `.probe/`, `.vscode/`, `local/kubejs/` e `config/spark/perfil.sparkprofile`, a verificação de higiene aponta os cinco; com o `.packwizignore` padrão do Warden (ARCHITECTURE §6.4), nenhum deles entra no `index.toml` depois do `packwiz refresh` (teste de integração com o packwiz real). |
| CA-T04-06 | Abrir a pasta de um pack da lista que foi movida ou renomeada mantém o identificador, o último teste e as preferências, passa a usar a pasta nova e avisa; a lista continua com um registro só. Vale também se a pasta antiga ficou vazia ou agora é de outro pack. |
| CA-T04-07 | Na lista da higiene (Abrir pack, aviso do cabeçalho e Exportar), `saves/` e `screenshots/` que estão na pasta vêm desmarcadas e o resto vem marcado; "Limpar" só tira as duas se a pessoa marcar. |

---

### T05 — Pack aberto: cabeçalho e seções (P0)

**Cabeçalho fixo** (em todas as telas do pack):
- **← Meus packs**; nome do pack com **Editar informações** (T11); versão do Minecraft, loader e versão, versão do pack.
- Avisos passageiros: "Mudanças do teste para revisar" (abre o resultado do teste, T15); "O pack mudou desde o início do teste" (T13).
- Botão **Salvar versão · N alterações** (T16); N é a quantidade de alterações não salvas (sem número quando não há nenhuma).
- Botão **▶ Testar** com menu **▾** (T13). Durante a preparação vira "Testando… ver progresso"; com o jogo aberto, "● Jogo aberto: ver teste"; durante a busca do culpado (T25), "Buscando o culpado: ver progresso". Todos levam à tela do teste. Com um perfil do teste que não é o padrão, o botão mostra o nome do perfil ("▶ Testar · PC fraco", T11).

**Menu lateral** (só existe dentro do pack), com ícone, nome e contador numa linha só. A descrição não ocupa a tela: aparece na dica do item, com o mouse ou o foco do teclado, e o leitor de tela a lê (pedido do dono de 25/12/2026, ADR-0160):

| Seção | Descrição na interface | Contador | Tela |
|---|---|---|---|
| Mods | Mods, resource packs e shaders | itens no pack | T06 (com T07–T10) |
| Configs | Arquivos de ajuste e scripts do pack | — | T12, T26 |
| Problemas | Saúde do pack, problemas e travamentos | problemas encontrados | T14 |
| ✦ Sensor Sculk | Conversar com o Sculk sobre um problema do pack | — | T14 |
| Histórico | Versões salvas e publicação | alterações não salvas | T17, T18 |
| Exportar | Gerar o pack para quem vai jogar | — | T19 |

O pack abre em Mods. A tela do teste (T13) não aparece no menu.

Logo abaixo de Mods, o menu tem a entrada **Loja de mods** ("Buscar e adicionar mods, resource packs e shaders"), sem contador. Ela abre a página Adicionar ao pack (T08) e fica marcada, no lugar de Mods, enquanto essa página está aberta. Não é uma sétima seção: é um atalho para uma tela de Mods. O menu fica sempre aberto, em qualquer tela do pack e largura de janela (decisão D42, ADR-0201).

**Regras:**
- O estado mostrado vem sempre do disco. Se a pasta do pack mudar por fora (editor externo, `git pull` manual), o Warden recarrega a seção em até 2 s e avisa com uma notificação discreta (P1; no P0 o Warden relê o disco ao abrir cada seção e antes de qualquer escrita).
- Toda escrita no pack passa por uma trava do pack: duas operações de escrita no mesmo pack nunca rodam ao mesmo tempo; a segunda espera na fila e aparece em Tarefas (T22).
- Nenhuma tela do pack tem abas (ADR-0026).

| CA | Critério |
|---|---|
| CA-T05-01 | Editar um config por fora e voltar ao Warden mostra o conteúdo novo sem reiniciar o app. |
| CA-T05-02 | Disparar "Atualizar todos" e "Remover mod" em sequência rápida resulta nas duas operações executadas em ordem, sem corromper `index.toml` (teste de concorrência). |
| CA-T05-03 | Sem pack aberto, nenhum item de pack aparece na interface; em qualquer tela do pack, o cabeçalho mostra o nome do pack e "← Meus packs", e o menu lateral tem exatamente as 6 seções da tabela e a Loja de mods, logo abaixo de Mods, sempre com o nome à vista (teste de componente das rotas). |

---

### T06 — Mods, Resource packs e Shaders (P0)

Seção **Mods**: uma lista única, agrupada por tipo (Mods, Resource packs, Shaders), com grupos recolhíveis e contagem. O comportamento é o mesmo nos três grupos; muda só o tipo de conteúdo e a pasta (`mods/`, `resourcepacks/`, `shaderpacks/`).

**Lista** (virtualizada; precisa ficar fluida com 500 itens):

| Coluna | Conteúdo |
|---|---|
| Ícone e nome | Nome do projeto (do `.pw.toml`); ícone do cache de metadados: a imagem do projeto, pedida ao servidor de imagens da fonte só para as linhas à vista ou perto delas, com o desenho gerado do nome enquanto ela não chega, sem internet ou quando a lista não tem a imagem (link, arquivo local e CurseForge sem chave). A imagem da CurseForge é pedida à API depois que a lista abre, só com a chave salva, e fica só na memória. Um pedido que falha é refeito sozinho com a lista aberta, sem aviso. |
| Versão | Versão legível (ex.: `0.6.0+mc1.21.1`). Modrinth: número da versão do cache local. CurseForge: nome do arquivo. Link/arquivo local: nome do arquivo. Nunca um ID interno. |
| Fonte | Modrinth, CurseForge, Link direto, Arquivo local. |
| Lado | Cliente e servidor / Só cliente / Só servidor. Editável na linha. |
| Atualização | Em dia / Atualização disponível / Não verificado / Não foi possível verificar / Não se aplica (arquivo local ou link). |
| Marcas | Fixado (P1), Opcional (P1), Problema (do diagnóstico, com cor por gravidade); (1.2) manutenção ("Removido do Modrinth", "Arquivado") e até dois grupos, com "+1" (T29, T31). |

**Ações:** buscar por nome (1.2: e pela nota, T31); filtrar por tipo, fonte, lado, "com atualização", "com problema" e, na 1.2, "Sem manutenção" (T29) e **Grupo** (T31) (caixas de seleção); (1.2) **Agrupar por: Tipo · Grupo · Nenhum** (T31); ordenar; selecionar vários e **Alterar lado**, **Remover**, **Atualizar** (a barra de ações aparece quando há seleção); **Adicionar** (T08); **Verificar atualizações** (T10); faixa "N atualizações disponíveis" com **Revisar e atualizar**; clicar abre Detalhes (T07) num painel lateral, sem sair da lista; (1.2) na barra de seleção, **Pôr no grupo ▾**, e no menu ⋯ da seção, **Grupos do pack…** (T31). Na 1.2, a segunda linha de cada mod mostra a nota no lugar da descrição, quando houver (T31). Arrastar arquivos `.jar`/`.zip` para a lista inicia "Adicionar arquivo local" (T08).

**Remover:** diálogo de confirmação que lista o que será removido e avisa "Estes mods dependem dele: …" quando houver, considerando a cadeia inteira (quem depende de quem depende dele; consultas do grafo, ADR-0034). P1: oferece também remover dependências que ficaram sem uso ("órfãs"). O Warden apaga o `.pw.toml` (ou o arquivo local) e atualiza o índice; não usa `packwiz remove` (R4 §2.3). O arquivo que você mesmo colocou no pack e que nenhuma versão salva guarda como está agora vai para a Lixeira do sistema, removendo um ou vários (ADR-0081). Antes de confirmar, o diálogo diz como voltar atrás: pelo Histórico, pela Lixeira ou adicionando o item de novo.

**Ver como: Lista · Grafo** (seletor de modo no fim da barra de busca e filtros, nos dois modos: ADR-0200; Grafo é P1): o grafo mostra **um mod no centro** (escolhido num seletor com busca, ou pelo link "Ver no grafo" dos detalhes), o que ele exige à esquerda e quem depende dele à direita, até 2 níveis. Tipos de ligação, sempre com legenda e nunca só pela cor: obrigatória (linha cheia), opcional ou recomendada (tracejada), incompatível (vermelha, com o ícone de alerta), inferida pela busca do culpado ou pelo log (pontilhada, com "inferida"); dependências embutidas aparecem dentro do nó do mod que as traz ("dentro do Create"). Cada nó mostra a mesma imagem que o mod tem na Lista (sem imagem, o desenho gerado do nome); o incompatível mostra o ícone de alerta no lugar dela. Ao lado, em texto: "Se você remover o Create, N mods param de funcionar: …", "Por que está no pack" e bibliotecas sem uso ("Kotlin for Forge: nenhum mod usa mais; pode ser removida"). Cada nó é um botão (teclado) que abre os detalhes (T07); as ligações também ficam listadas em texto. Opção "Ver o pack inteiro" com as bibliotecas agrupadas (P1, para packs pequenos; acima de 150 nós o Warden avisa que fica difícil de ler).

**Estados:**
- Vazio: "Nenhum mod ainda." + **Adicionar mods**.
- Item com arquivo inválido: a linha aparece com "Arquivo inválido" e ações **Ver erro** e **Abrir no editor de texto**; os demais itens continuam normais (um arquivo ruim nunca derruba a lista).
- Arquivo na pasta que não está no índice: linha com "Fora do índice" e ação **Incluir no pack**.

| CA | Critério |
|---|---|
| CA-T06-01 | Um `.pw.toml` com TOML inválido aparece como item com erro e os outros 99 itens aparecem normalmente. |
| CA-T06-02 | A coluna Versão nunca mostra um ID do Modrinth (8 caracteres alfanuméricos) nem um file-id numérico da CurseForge (teste de componente com dados reais). |
| CA-T06-03 | Mudar o lado de 10 mods de uma vez grava `side` nos 10 `.pw.toml`, atualiza o índice uma única vez e o diff do git mostra só as linhas `side`. |
| CA-T06-04 | Remover um mod apaga o `.pw.toml` e a entrada do `index.toml`; `packwiz refresh` seguinte não produz diferença. |
| CA-T06-05 | Com 500 itens, rolar a lista mantém 60 quadros por segundo em máquina de referência (medido no teste de desempenho A-04). |
| CA-T06-06 | Num pack de teste com a cadeia A → B → C (A depende de B, que depende de C), remover C lista B e A como dependentes; uma biblioteca que nenhum mod usa mais aparece como "sem uso"; as consultas consideram `provides` e jar-in-jar (teste de domínio com o modelo do diagnóstico). |
| CA-T06-07 | (P1) No modo Grafo, com o Create no centro de um pack de teste, aparecem à esquerda as dependências obrigatórias (com as embutidas dentro do nó) e à direita os dependentes, com o tipo de cada ligação na legenda e na lista em texto; todos os nós são alcançáveis por teclado e abrem os detalhes; `axe` sem violações (teste de componente). |
| CA-T06-08 | Remover um ou vários itens manda para a Lixeira do sistema o arquivo que a pessoa colocou no pack e que nenhuma versão salva guarda como está no disco; o diálogo diz, antes de confirmar, se o item volta pelo Histórico, pela Lixeira ou adicionando de novo; se a Lixeira recusar, o arquivo fica no pack e tentar de novo na mesma janela remove só o que sobrou. |

---

### T07 — Detalhes do item (P0)

**Conteúdo:** ícone, nome, autores, link da página (abre no navegador), descrição (Modrinth em Markdown; CurseForge em HTML, ambas higienizadas), informações da versão instalada (número, versões do Minecraft, loaders, data, nome do arquivo, tamanho, hashes), lado (editável), **Depende de** (obrigatórias, opcionais e incompatíveis, cada uma com estado "no pack" ou "falta"), **Usado por** (itens que dependem deste), **Por que está no pack** ("Você adicionou" ou a cadeia até um mod escolhido por você: "exigido por Sophisticated Backpacks, que você adicionou"), link **Ver no grafo** (P1), changelog da versão instalada.

**O que este mod altera no jogo** (P1, raio-x de mixins, ADR-0034): resumo ("Altera 214 partes do jogo, em 3 configs. 2 também alteradas por outros mods.") e as sobreposições com outros mods, cada uma com o ponto do jogo (nome legível quando houver), o tipo de alteração, o risco (alto, médio, baixo, com selo e palavra) e o motivo em linguagem simples, inclusive os rebaixadores ("compatibilidade intencional", "pode ser desligado pelo próprio mod", "par conhecido como compatível"). **Ver todas as alterações** troca o conteúdo do mesmo painel pela lista completa (filtrável por texto e por risco), com "← Detalhes do mod". Mods sem mixins: "Este mod não altera o código do jogo por mixins." A linguagem é sempre "alteram o mesmo ponto do jogo", nunca "são incompatíveis".

**Blocos da 1.2:** **Nota e grupos** no topo do painel (T31); **Segurança do arquivo**, com o resultado da checagem e a evidência (T28); **Manutenção**, quando o mod foi removido, arquivado ou parou de ser atualizado, com **Procurar substituto**, que troca o conteúdo do painel pela lista de substitutos com "← Detalhes" (T29).

**Ações:** Atualizar (quando houver), Remover, Abrir página; em **Mais opções**: **Trocar de versão** (P1: escolher qualquer versão compatível, inclusive mais antiga), **Opcional** e **Fixar versão** (P1, ver T11).

**Regras:** dados da CurseForge são buscados na hora e não são guardados em disco (termos da CurseForge, R3 §3.2). Dados do Modrinth ficam no cache local.

| CA | Critério |
|---|---|
| CA-T07-01 | Uma descrição com `<script>` ou `onerror=` não executa código (teste de componente com HTML malicioso). |
| CA-T07-02 | Sem internet, os detalhes de um mod do Modrinth abrem do cache; os de um mod da CurseForge mostram "Detalhes indisponíveis sem internet" e ainda exibem nome, arquivo, lado e hash a partir do `.pw.toml`. |
| CA-T07-03 | "Por que está no pack" de uma biblioteca mostra a cadeia até o mod adicionado pelo usuário; de um mod adicionado diretamente, "Você adicionou" (teste de domínio com pack de teste). |
| CA-T07-04 | (P1) Para cada jar do corpus do raio-x (pelo menos Sodium, Lithium, Iris e ModernFix no Fabric 1.20.1; Embeddium, Oculus, ModernFix e FerriteCore no Forge 1.20.1; Sodium, Iris e FerriteCore no NeoForge 1.21.1, inclusive o jar aninhado em `META-INF/jarjar/`), o inventário (configs, classes de mixin e alterações por tipo) bate com o resultado dourado; nenhuma classe gera erro de leitura. |
| CA-T07-05 | (P1) As regras de risco seguem ARCHITECTURE §9.6: dois `@Redirect` no mesmo `@At` = alto; `@Overwrite` + injeção no corpo = médio; só `@Inject` = baixo; com plugin de mixin em todos os envolvidos ou mixin de compatibilidade (referencia classes do outro mod), o risco desce um nível e o motivo aparece; nenhuma sobreposição bloqueia o teste (testes de domínio com jars sintéticos e reais). |

---

### T08 — Adicionar: página de descoberta, busca combinada, link e arquivo (P0; partes P1 indicadas)

Página **Adicionar ao pack** dentro do pack, aberta pelo botão **Adicionar** da seção Mods ou pela **Loja de mods** do menu do pack. Ela ocupa toda a largura ao lado do menu, que continua aberto, e o cabeçalho do pack continua visível (decisões D15 e D42, ADR-0201). No topo, "← Mods" com quantos itens entraram ("· 2 adicionados") e **Escolher arquivo do computador…**. Sem abas (esboço aprovado: `design/bug-01/adicionar.html`, opção 4; ADR-0068):
- seletor **Tipo** (Mods, Resource packs, Shaders e, P1, **Modpacks**), que já vem no tipo de onde você clicou;
- um **campo único** que busca pelo nome ou aceita um **link colado** (o Warden reconhece o link pelo formato);
- o seletor **Lista | Cartões** ao lado da busca. **Lista** é a tabela densa: linhas de ~40 px com nome e autor, resumo, downloads, atualizado, fonte e situação; clicar no título de **Nome** ordena o que já foi carregado, e **Downloads** e **Atualizado** pedem a busca já ordenada. **Cartões** é a grade de cartões baixos, com quantas colunas de pelo menos 300 px couberem (4 numa janela de 1920 px, mesmo com o detalhe aberto), com ícone, resumo de 2 linhas e o botão **Marcar**. O que foi marcado continua marcado ao trocar, e o app lembra o último modo;
- abaixo, uma linha discreta com cadeado: "Só versões para Minecraft 1.21.1 com NeoForge, no Modrinth e na CurseForge.", com a legenda das marcas das fontes;
- arrastar arquivos para a janela (ou para a lista de Mods) também adiciona.

Duas colunas: à esquerda os **resultados** (com rolagem própria) e a barra dos marcados; à direita os **filtros**, iguais nos dois modos: **Categoria** em lista curta (8 e "Mais N categorias", sem texto quebrando; a categoria que só existe numa loja leva a marca discreta dela), **Funciona em** (Qualquer, Cliente, Servidor), **Mostrar também** (Bibliotecas; O que já está no pack; Mods sem versão para o pack), **Fonte** (com as duas fontes ligadas) e **Limpar**. Clicar no nome de um mod mostra o **detalhe** dele (a pré-visualização) no lugar dos filtros, com "← Filtros" para voltar.

**Início (P0), com o campo vazio:** "Populares" e "Atualizados recentemente", já filtrados para o pack, na Lista ou nos Cartões, com a contagem ("17 de 2.481") e **Ver todos** (a busca completa já ordenada). O que já está no pack aparece com o selo **No pack**, sem caixa. As **bibliotecas** (Modrinth `library`, CurseForge "API and Library") ficam escondidas por padrão: uma linha "N bibliotecas escondidas (entram sozinhas quando um mod precisa): … **Mostrar**" na Lista, um grupo fechado "Bibliotecas populares (N)" nos Cartões; aparecem quando você busca pelo nome, escolhe a categoria Bibliotecas ou liga "Mostrar também: Bibliotecas". As **categorias** têm nomes em português de um mapeamento curado que junta as categorias do Modrinth e da CurseForge (categoria sem par filtra só a fonte que a tem). P1: "Kits de desempenho" da faixa do pack (ADR-0033), que abrem no diálogo Adicionar itens (T09) com as caixas marcadas. Orçamento: no máximo 3 requisições por fonte para montar o início.

**Seleção múltipla (P0):** cada resultado tem uma caixa de seleção (nos Cartões, o botão **Marcar**); a barra fixa embaixo mostra a contagem, os nomes, as dependências obrigatórias que já dá para saber ("Já sabemos de 1 obrigatória: Balm.") e **Adicionar N ao pack →**, que abre **um** diálogo Adicionar itens (T09) para o conjunto. Itens "No pack" não têm caixa.

**Busca combinada (Modrinth + CurseForge; ADR-0027):**
- Uma busca consulta as duas fontes ao mesmo tempo e mostra **um resultado só**. Cada item mostra a fonte: "Modrinth", "CurseForge" ou "Modrinth e CurseForge".
- **Sem duplicatas:** o mesmo mod nas duas fontes vira um item só. Na lista, são o mesmo mod quando autor e nome (ou slug) coincidem nas duas fontes. Na pré-visualização, o Warden confere o arquivo da versão escolhida pelo SHA-1 nas duas fontes e avisa se forem diferentes. O item unificado tem o seletor **Fonte**; o padrão é o Modrinth (informa o lado e tem cache local).
- **Ordem:** relevância intercalada pela posição em cada fonte, sem favorecer nenhuma; ordenar por downloads, atualização recente ou novos usa os valores de cada fonte (na Lista, pelos títulos das colunas; nos Cartões, por **Ordenar**). O filtro **Fonte** (as duas, só Modrinth, só CurseForge) fica na coluna de filtros.
- Filtros já aplicados e travados por padrão: versão do Minecraft do pack, loader do pack (mods) e tipo de projeto (a linha com cadeado). "Mostrar também: Mods sem versão para o pack" desligado por padrão.
- Filtros extras (na coluna de filtros): categoria, Funciona em (cliente/servidor), Mostrar também, fonte.
- Resultado: ícone, nome, autor, resumo, downloads, data da última atualização, fonte e a situação: **No pack**, "Sem versão", **Biblioteca** ou, na CurseForge, "Download manual" quando o autor bloqueou downloads por apps de terceiros.
- Rolagem infinita, 20 itens por página (já combinados).
- Clicar abre a pré-visualização com seletor de fonte (quando houver duas) e de versão. Versão padrão: a mais nova compatível do canal configurado (padrão: só versões estáveis; beta/alpha só com a opção em Configurações). A pré-visualização é uma página rolável, **sem abas**, com um índice fixo "Descrição · Galeria · Versões · Dependências · Links": cabeçalho (ícone, nome, autor, fontes, downloads, atualização, licença, lado, **Adicionar ao pack**); **descrição** (P0) com a higienização da ARCHITECTURE §18 (no Modrinth, `rehype-raw` antes de `rehype-sanitize`; vídeos viram miniatura com "Abrir no navegador", nunca `iframe`); P1: **galeria** (miniaturas; clicar mostra a imagem grande sobre a página), **versões** filtradas para o pack com o changelog de cada uma (expansível; na CurseForge, buscado só ao abrir a linha), **dependências** (obrigatórias, opcionais, incompatíveis, cada uma com "Já no pack" ou "Será adicionada") e **links** (issues, código, wiki, Discord; abrem no navegador).
- **Ordenar por downloads ou atualização** com as duas fontes mescla pelos números de cada uma; relevância continua intercalada pela posição (ADR-0027).
- **Adicionar ao pack** abre o diálogo Adicionar itens (T09). Depois de adicionar, a busca continua aberta e o item passa a mostrar "No pack".
- **Imagens da CurseForge (P1):** servidas por um protocolo próprio do Warden, só em memória, para que o cache de disco do WebView não guarde dados da API (termos da CurseForge; ARCHITECTURE §17).
- **Sem chave da CurseForge:** a busca mostra só o Modrinth, com o aviso "Mostrando só o Modrinth. Para buscar também na CurseForge, informe sua chave em Configurações." e **Abrir Configurações**; nenhuma requisição vai para a CurseForge. **Chave recusada:** o mesmo, com "A CurseForge recusou a chave. Confira em Configurações."
- **Uma fonte com erro** (fora do ar, tempo esgotado): mostra os resultados da outra, com "Não foi possível buscar no <fonte> agora." e **Tentar de novo**.

**Link** (colado no campo único):
- Aceita link de projeto ou versão do Modrinth (resolvido pela API do Modrinth), link de projeto ou arquivo da CurseForge (passa pelo packwiz, conforme decisão do dono; ADR-0006) e link direto `https://` para um arquivo `.jar`/`.zip`.
- Link de **projeto** (Modrinth ou CurseForge) abre a pré-visualização com o seletor de versão, igual à busca; link de **arquivo/versão** usa exatamente aquele arquivo, avisando se ele não for compatível com o pack ou não for do canal configurado.
- Para link direto: o Warden baixa uma vez, calcula o hash, lê os metadados (se for mod), pede o tipo (mod, resource pack, shader) e grava a referência. Links `http://` são recusados.
- (1.2) Antes de gravar, o jar baixado passa pela checagem de segurança (T28); com erro de segurança, só **Cancelar** ou **Confiar neste arquivo…**.

**Arquivo:**
- Escolher um ou vários arquivos (ou arrastar para a lista).
- A lista de arquivos ocupa o lugar dos resultados. Digitar na busca, colar um link, trocar o tipo ou mexer num filtro fecha a lista e mostra a busca; os arquivos ainda não adicionados precisam ser escolhidos ou arrastados de novo (decisão do dono, 25/12/2026).
- Para cada arquivo: o Warden lê os metadados (loader, versão do Minecraft) e procura o mesmo arquivo pelo hash no Modrinth e na CurseForge.
  - Encontrado: "Este arquivo é o Sodium 0.6.0 do Modrinth." com **Adicionar como referência ao Modrinth (recomendado)** ou **Adicionar como arquivo local**.
  - Não encontrado: entra como arquivo local (copiado para a pasta do pack).
  - (1.2) Encontrado ou não, o arquivo passa pela checagem de segurança (T28) antes de ser copiado: um arquivo que diz ser um mod oficial mas não confere com ele, ou que tem um sinal conhecido, só entra com **Confiar neste arquivo…**; pontos de atenção aparecem no diálogo, sem impedir.
- Loader ou versão do Minecraft incompatíveis: bloqueia com a explicação e oferece **Adicionar mesmo assim** (fica marcado como problema no diagnóstico).

**Regras comuns:**
- Nunca escolher um resultado sozinho: o que entra no pack é sempre o item que o usuário clicou (R3 §1.2).
- O lado é preenchido automaticamente a partir dos dados do Modrinth (tabela em ARCHITECTURE §6.2) ou dos metadados do jar. CurseForge, link e arquivo sem metadado de lado: "Cliente e servidor" com aviso "Lado desconhecido — confira se é só de cliente".
- Nomes de arquivo de referência são únicos no pack inteiro (ARCHITECTURE §6.2).

| CA | Critério |
|---|---|
| CA-T08-01 | Buscar "sodium" num pack Fabric 1.21.1 retorna o Sodium entre os 3 primeiros; adicionar grava `mods/sodium.pw.toml` com `[update.modrinth]`, hash `sha512` e `side = "client"`. |
| CA-T08-02 | Buscar "not enough items" num pack Forge 1.7.10 e escolher o NEI (resultado da CurseForge) adiciona o NEI (não outro resultado). |
| CA-T08-03 | Colar `https://www.curseforge.com/minecraft/mc-mods/jei` no campo de busca num pack Forge 1.20.1 adiciona o JEI via packwiz; o resultado é idêntico ao de adicionar o JEI pela busca da CurseForge (mesmo `.pw.toml`, exceto campos de lado definidos pelo Warden). |
| CA-T08-04 | Arrastar o `.jar` do Sodium baixado do Modrinth oferece "referência ao Modrinth"; aceitar grava `.pw.toml`, não copia o jar. |
| CA-T08-05 | Arrastar um jar Fabric num pack Forge mostra o bloqueio com explicação; "Adicionar mesmo assim" copia o arquivo e o diagnóstico passa a mostrar o erro de loader. |
| CA-T08-06 | Sem chave da CurseForge, a busca mostra só resultados do Modrinth, com o aviso descrito; nenhuma requisição é feita à CurseForge (verificado por mock). |
| CA-T08-07 | Um link `http://` é recusado com mensagem; nenhum arquivo é baixado. |
| CA-T08-08 | Com servidores simulados em que o JEI existe no Modrinth e na CurseForge com o mesmo arquivo, buscar "jei" num pack Forge 1.20.1 mostra o JEI uma única vez, marcado "Modrinth e CurseForge"; escolher a fonte CurseForge na pré-visualização grava `mode = "metadata:curseforge"`, e a Modrinth grava `[update.modrinth]`. Um mod só da CurseForge aparece marcado "CurseForge". |
| CA-T08-09 | Com a CurseForge respondendo erro 500 (simulado), a busca mostra os resultados do Modrinth e o aviso de fonte indisponível; com o Modrinth fora, mostra os da CurseForge; a interface nunca fica carregando para sempre. |
| CA-T08-10 | Com o campo vazio num pack Forge 1.20.1, o início mostra "Populares", "Atualizados recentemente" e as categorias, usando no máximo 3 requisições por fonte (servidor simulado contando chamadas); o que já está no pack aparece com "No pack" e as bibliotecas ficam escondidas numa linha; escolher a categoria "Tecnologia" filtra as duas fontes pelas categorias mapeadas. |
| CA-T08-11 | Marcar 3 resultados e clicar em "Adicionar 3 ao pack" abre um único diálogo Adicionar itens com os 3 e as dependências deles; confirmar grava tudo de uma vez (uma transação, um `refresh`); falha simulada no meio não deixa nenhum `.pw.toml` novo. Trocar entre Lista e Cartões mantém o que foi marcado. |
| CA-T08-12 | Uma descrição do Modrinth com HTML misturado ao Markdown (`<h1 style>`, `<iframe>` do YouTube, `<img onerror>`, `<script>`) aparece formatada, sem `iframe`, sem estilo inline e sem executar código; o vídeo vira miniatura com "Abrir no navegador" (teste de componente). |
| CA-T08-13 | (P1) A pré-visualização mostra galeria, versões com changelog e dependências com "Já no pack"/"Será adicionada"; na CurseForge, o changelog só é pedido ao abrir a linha (servidor simulado contando chamadas); nenhuma imagem da CurseForge fica no cache de disco do WebView (verificado pela pasta de dados do WebView depois de uma sessão). |

**Navegar por modpacks (P1; R5B §6):** com Tipo = **Modpacks**, os resultados são modpacks das duas fontes, já filtrados para o loader e a versão do pack. Abrir um modpack mostra, no painel da direita, o cabeçalho (nome, autor, downloads, versão do modpack, licença do projeto, com aviso quando não for livre) e **Mods deste modpack (N)**, com caixas de seleção e o estado de cada mod:
- **Já no seu pack** (pelo projeto na mesma fonte ou pela deduplicação entre fontes), sem caixa;
- **Compatível** (existe versão para o Minecraft e o loader do seu pack), com caixa;
- **Sem versão para o seu pack**, desabilitado, com o motivo;
- **Arquivo fora das lojas** (jars dentro do modpack), desabilitado: o Warden não copia jars de pacotes de terceiros.

Filtro "Só os que não estão no seu pack"; seletor **Versão**: "a mesma do modpack (testada junto)" (padrão quando o modpack é da mesma versão e do mesmo loader) ou "a mais nova compatível". **Adicionar N selecionados** abre um diálogo de dependências só (T09). No Modrinth, a lista de mods vem das dependências `embedded` da versão do modpack e, para detalhes, do `modrinth.index.json` lido por partes (HTTP Range), sem baixar o arquivo inteiro; na CurseForge, do `manifest.json` lido do mesmo jeito, só em memória. Modpack da CurseForge que bloqueia apps de terceiros: "Este modpack não pode ser aberto por apps de terceiros. Abra a página na CurseForge."

| CA | Critério |
|---|---|
| CA-T08-14 | (P1) Abrir um modpack do Modrinth (servidor simulado com dados reais gravados do "Create+") usa no máximo 4 requisições para listar os mods, marca corretamente "Já no seu pack", "Compatível", "Sem versão para o seu pack" e "Arquivo fora das lojas", e "Adicionar 5 selecionados" abre um único diálogo de dependências com as versões escolhidas pelo seletor Versão. |
| CA-T08-15 | (P1) A leitura por partes do `.mrpack` busca o `modrinth.index.json` com no máximo 6 requisições Range num arquivo de 3,5 MB (servidor simulado que conta bytes); se o servidor não aceitar Range, o Warden baixa o arquivo inteiro até 200 MB, com aviso, e recusa acima disso. |
| CA-T08-16 | (P1) Abrir um modpack da CurseForge lê o `manifest.json` por partes e não grava nenhuma resposta da API nem o manifesto em disco (inspeção da pasta de dados depois da sessão). |

---

### T09 — Dependências e conflitos ao adicionar (P0)

Diálogo **Adicionar itens**: aparece antes de gravar qualquer coisa no pack, para um item ou vários de uma vez (seleção múltipla, kit de desempenho, mods de um modpack, link, arquivo achado pelo hash). Esboço aprovado: `design/bug-01/adicionar-itens.html`, opção 4 · Árvore + detalhe (ADR-0068).

**Árvore, à esquerda:** um bloco por mod escolhido, com versão (número limpo, sempre no mesmo formato) e fonte; o que só ele pede fica pendurado nele (e o que só a pendurada pede, pendurado nela), com o papel ("obrigatória", "opcional") e a situação em um selo só. O que mais de um item pede aparece **uma vez**, em **Em comum**, com "Pedida por A e B". Desmarcar um mod apaga o galho dele; o que fica de fora continua na árvore, apagado, com selo ("Desmarcado", "Não entra", "Sem versão").
- **Obrigatórias** (resolvidas em cadeia): marcadas. Desmarcar mostra o selo "Jogo pode não abrir" e, no detalhe, "Sem X, o jogo provavelmente não abre" com **Marcar de novo**.
- **Já no pack:** na árvore com ✓ e o selo "no pack", sem caixa.
- **Opcionais:** desmarcadas; só entram se você marcar e o mod que as pede entrar.
- **Sem versão compatível:** "Nenhuma versão de X para 1.20.1 · Forge." O item principal ainda pode ser adicionado (a falta aparece no diagnóstico).
- **Incompatibilidades declaradas** com itens do pack (Modrinth `incompatible`, CurseForge "incompatível", metadados do jar `breaks`/`incompatible`) ou entre os próprios itens: selo "Incompatível" e, no detalhe, o aviso com quem declarou, o motivo (quando o autor informar) e **Não adicionar X**.
- **Duplicado entre fontes:** "X já está no pack pela CurseForge" com **Manter o do pack (não adicionar)** (padrão; manter os dois faria o jogo travar com mod duplicado) e **Trocar pela versão do Modrinth**.

**No topo da árvore:** o que pede decisão numa linha só ("2 itens precisam de você antes de adicionar: Embeddium incompatível com Sodium · FerriteCore já está no pack pela CurseForge"; clicar no nome abre o detalhe com o botão que resolve) e o aviso de **lado não informado**, uma vez ("Lado não informado em 5 itens: … Entram no cliente e no servidor (o normal). Só confira se for montar um servidor.").

**Detalhe, à direita:** a conta em blocos no alto ("7 itens vão entrar no pack": escolhidos + obrigatórias + opcionais, cada bloco abre o item) e o porquê do item clicado: papel e quem pede ou o que traz, o problema dele (com a ação), o que faz, situação, versão, arquivo, fonte e lado.

**Conta e botão:** a mesma conta no título ("Adicionar 7 itens ao pack"), no rodapé ("3 escolhidos + 2 obrigatórias + 2 opcionais = 7 itens") e no botão (**Adicionar 7 itens**); "Pedida por" só cita quem entra. A gravação é atômica: ou todos os itens confirmados entram, ou nenhum.

| CA | Critério |
|---|---|
| CA-T09-01 | Adicionar um mod Fabric que exige Fabric API num pack sem ela lista a Fabric API como obrigatória e marcada; confirmar grava os dois `.pw.toml` e atualiza o índice uma vez. |
| CA-T09-02 | Num pack NeoForge 1.21.1 com Sodium, adicionar o Embeddium mostra a incompatibilidade declarada pela API do Modrinth. |
| CA-T09-03 | Falha de rede no meio da gravação (simulada) não deixa nenhum `.pw.toml` novo no pack. |
| CA-T09-04 | Adicionar pelo Modrinth um mod que já está no pack pela CurseForge (detectado por projeto equivalente ou hash do arquivo) mostra a opção de substituir. |
| CA-T09-05 | Adicionar de uma vez dois mods que exigem a mesma biblioteca lista a biblioteca uma vez só; dois itens escolhidos que se declaram incompatíveis geram o aviso antes de gravar. |

---

### T10 — Atualizações (P0 individual; P1 "Atualizar todos")

**Verificar:** botão na seção Mods e verificação automática ao abrir o pack se a última tiver mais de 24 h (configurável). A verificação automática que falha por causa da rede não vale como feita: reabrir o pack ou voltar à seção Mods tenta de novo depois de 5 minutos e, se nenhuma fonte respondeu, o resultado anterior continua na lista, com a data dele. Modrinth: uma única consulta em lote para o pack inteiro. CurseForge: consulta em lote por projeto. As versões do Minecraft que o pack também aceita (`acceptable-game-versions`) valem quando o item não tem versão para a principal. Um único "produtor" calcula o estado de cada item (R4 §2.4); a lista e os contadores leem desse mesmo resultado.

**Estados por item:** Em dia; Atualização disponível (mostra a versão nova); Não verificado (nunca checado); Não foi possível verificar (erro, com motivo); Não se aplica (arquivo local, link direto). Itens fixados (P1) mostram "Fixado" e não entram em "Atualizar todos".

**Atualizar um item (P0):** mostra versão atual → nova, changelog das versões no meio (Modrinth) ou da nova (CurseForge), novas dependências obrigatórias. **Atualizar** grava a nova referência e atualiza o índice.

**Atualizar todos (P1):** tela de revisão com cada item (imagem e nome, atual → nova, canal, changelog recolhível que só é buscado ao abrir, caixa marcada), novas dependências e incompatibilidades novas. Cria ponto de segurança antes. Depois de aplicar, roda o diagnóstico rápido.

| CA | Critério |
|---|---|
| CA-T10-01 | Num pack com 200 mods do Modrinth, a verificação faz no máximo 3 requisições à API do Modrinth (teste com servidor simulado contando chamadas). |
| CA-T10-02 | O botão Atualizar de uma linha só fica habilitado quando o estado da linha é "Atualização disponível". |
| CA-T10-03 | Com o canal "só estáveis", uma versão beta mais nova não é oferecida. |
| CA-T10-04 | Falha de rede numa verificação deixa os itens em "Não foi possível verificar", nunca em "Em dia". |

---

### T11 — Informações do pack, ajustes do teste, opcionais e fixar versão

**Informações do pack (P0):** diálogo aberto por **Editar informações**, ao lado do nome do pack no cabeçalho (T05): nome, autor, descrição (gravados no `pack.toml`), versão do loader (trocar para outra versão do mesmo loader; P1). Mostrar a pasta do pack e Apagar pack (P1) também ficam aqui.

**Ajustes do teste neste computador (P0):** diálogo aberto pelo menu **▾** do Testar (T13). Não fazem parte do pack e não contam como alteração não salva: memória do teste (Automático ou valor fixo; ver T13), Java do teste (Automático ou um Java instalado), argumentos extras da JVM (validados contra a versão do Java; argumentos desconhecidos geram aviso), "Recriar instância de teste" (apaga a instância, que é refeita no próximo teste; pergunta se mantém os mundos de teste, o do teste com servidor inclusive). Recriar guarda sempre o histórico de testes, travamentos e buscas do culpado terminadas e a escolha dos mods opcionais; as mudanças do teste ainda não trazidas para o pack e a busca do culpado pausada somem, e o diálogo diz isso (ADR-0120).

**Java automático (ADR-0029):** o mais novo que funciona com a versão do Minecraft e o loader do pack, sempre na atualização mais recente desse Java (regra em ARCHITECTURE §7.3). A tela mostra a versão escolhida e o motivo; quando não é o Java mais novo, mostra "Por que não o Java N?" com a explicação (ex.: "O Forge 1.7.10 e 1.12.2 só abre no Java 8. A partir do Java 9 ele trava ao iniciar.").

**Mods opcionais (P1):** no detalhe do item, "Opcional" com descrição e "ligado por padrão". Grava a tabela `[option]` do `.pw.toml`. Aviso fixo: "O app do Modrinth instala todos os opcionais; o formato da CurseForge não suporta lado." Em Ajustes do teste, o usuário escolhe quais opcionais ligar na instância (padrão: os "ligados por padrão").

**Fixar versão (P1):** "Fixar versão" (em Mais opções do item, T07) grava `pin = true`; itens fixados não são atualizados em lote e mostram o cadeado.

**Perfis do teste (P1; R5B §4.1):** o diálogo Ajustes do teste ganha, no topo, o seletor **Perfil** (Padrão, mais os que você criar) com **Novo perfil**, **Renomear** e **Apagar**. Um perfil é um conjunto com nome de: memória, Java, argumentos da JVM, mods opcionais ligados, tamanho da janela e **Ao abrir o jogo**: "Menu principal" ou "Entrar direto no mundo de teste" (Quick Play; Minecraft 1.20 ou mais novo; nas versões antigas a opção aparece desabilitada com o motivo). Os perfis ficam neste computador, por pack, e não contam como alteração do pack. O menu ▾ do Testar mostra o grupo **Perfil do teste** para trocar com um clique; o botão Testar mostra o perfil quando não é o Padrão. Memória acima de 75% da RAM do computador gera aviso. Argumentos que impedem a leitura de memória pelo Warden (`-XX:+PerfDisableSharedMem`, `-XX:-UsePerfData`) geram aviso com **Remover estes argumentos** (ADR-0038).

| CA | Critério |
|---|---|
| CA-T11-01 | Mudar o nome do pack altera só a linha `name` do `pack.toml` (diff de uma linha) e o índice continua válido. |
| CA-T11-02 | Marcar um mod como opcional grava `[option] optional = true` com `description` e `default`; a instância de teste do Warden, sem escolha em Ajustes do teste, instala ou não o mod conforme `default` (teste com `default = true` e `false`). O packwiz-installer real em modo sem interface (`-g`, o do "Testar como o jogador recebe") liga todos os opcionais, qualquer que seja o `default` (teste de conformidade). |
| CA-T11-03 | Para um pack Forge 1.20.1, Ajustes do teste mostra "Automático: Java 17" e o motivo de não usar o Java mais novo; para um pack Forge 1.7.10, "Automático: Java 8" com o motivo do Forge antigo; para a versão mais nova do Minecraft, o Java mais novo, sem explicação extra (teste de componente com a política de L-01). |
| CA-T11-04 | (P1) Criar o perfil "PC fraco (4 GB)", escolhê-lo no menu ▾ e testar lança o jogo com `-Xmx4G`; o botão mostra "Testar · PC fraco"; nenhum arquivo do pack muda (hash da pasta antes e depois). |
| CA-T11-05 | (P1) Com "Entrar direto no mundo de teste" num pack 1.20.1, a linha de comando gerada tem `--quickPlaySingleplayer` com a pasta do mundo e o jogo entra no mundo sem passar pelo menu (golden test da linha de comando + roteiro manual); num pack 1.19.2, a opção aparece desabilitada com o motivo. |

---

### T12 — Configs (P0 editor de texto e busca; P1 formulário e padrões)

**Objetivo:** editar as configurações do pack e, durante os testes, as da instância. A descrição da seção passa a ser "Arquivos de ajuste e scripts do pack" (decisão D20); scripts KubeJS e CraftTweaker abrem no mesmo editor, com os recursos de T26.

**Layout em três colunas** (ADR-0067; esboço aprovado `design/bug-01/configs.html`):
- **Esquerda, "Configs":** o seletor **Do pack | Do teste local | Comparar**, uma busca só e a árvore. Colunas cortam nomes longos com reticências; o foco do teclado é uma linha fina por dentro do item.
- **Meio, editor:** Formulário | Texto, com uma faixa colorida dizendo para onde o arquivo vai ("Vai para os jogadores", "Só neste teste", "Só neste computador").
- **Direita, Detalhes:** formato, tamanho, se foi alterado, onde está, diferenças com o pack, avisos, **Tirar do pack…** (num arquivo que está no pack) e **Marcar como pessoal**, onde valem (tabela abaixo). Recolhível pelo botão **Detalhes**.

**Origens e grupos:** a seção junta o pack e a instância de teste (as configs dos mods só nascem na instância quando o jogo abre). A árvore tem três grupos:
- **No pack:** `config/`, `defaultconfigs/`, `kubejs/`, `scripts/` e demais arquivos de texto do pack. Vai para os jogadores.
- **Só no teste:** o jogo criou na instância de teste (`config/`, `defaultconfigs/`, `saves/<mundo>/serverconfig/`) e o arquivo nunca foi para o pack. Edições aqui valem só para o teste e aparecem depois em "O que mudou durante o teste" (T15). O botão **Editar configs do teste** (T13) abre a seção já em "Do teste local", com aviso fixo e **Voltar ao teste**.
- **Só neste computador** (com cadeado): as configs pessoais (abaixo).

"Do pack" mostra só o que está no pack e, quando há configs só no teste, o aviso "N configs estão só no teste" com **Ver no teste local**. Antes do primeiro teste não existe instância e só "Do pack" tem arquivos: enquanto for assim, ela mostra também o grupo **Só neste computador**, com cadeado, quando há configs pessoais guardadas, e dali dá para desfazer com **Deixar de ser pessoal…** (ADR-0171).

**Comparar:** põe o arquivo do teste e o do pack lado a lado, com a diferença por chave (formatos sem leitura por chave contam linhas) e setas por chave: **→** traz o valor do teste para o pack e **←** volta ao do pack.

**Trazer para o pack e Voltar ao do pack:** quando a config do teste difere do pack, o editor mostra "no pack: X" e **Trazer para o pack** em cada chave; no modo Texto, as linhas diferentes do pack ficam marcadas. Trazer grava o arquivo inteiro ou só as chaves escolhidas, pela mesma transação das outras mudanças do pack, com atualização do índice (`packwiz refresh`). **Voltar ao do pack** grava o valor do pack na instância de teste.

**Menu da árvore (ADR-0172; decisão D43):** cada linha com alguma ação tem o botão ⋯, que aparece com o mouse na linha, com o foco do teclado e na linha aberta. O clique direito e Shift+F10 (ou a tecla de menu) abrem o mesmo menu, e abrir o menu não muda o arquivo aberto. Ele só oferece o que vale para a linha:

| Linha | Ações |
|---|---|
| Arquivo só no teste | **Trazer para o pack** (se o pack leva esse arquivo), **Marcar como pessoal** |
| Arquivo no pack, de uma pasta de configs ou de opções do jogo | **Tirar do pack…**, **Marcar como pessoal** |
| Outro arquivo do pack (`servers.dat`, `icon.png`, `openloader/`…) | Nenhuma: a linha não tem o ⋯ |
| Config pessoal | **Deixar de ser pessoal…** |
| Pasta em "Só no teste" | **Trazer a pasta para o pack…** |
| Pasta em "No pack" | **Tirar a pasta do pack…** (se for uma pasta de configs) |
| Cabeçalho "Só no teste" | **Trazer todas para o pack…** |

Pasta e grupo agem nos arquivos que a árvore mostra: com um filtro ligado, só nos filtrados. A confirmação diz quantos são e quantos ficam de fora porque o pack não os leva (configs de mundo e o que o `.packwizignore` exclui). O lote é uma gravação só: ou todos mudam, ou nenhum, e o erro diz qual arquivo falhou. Configs pessoais nunca entram.

**Tirar do pack** (árvore, faixa do editor ou Detalhes; ADR-0172): o arquivo sai do pack e do índice, os jogadores deixam de recebê-lo na próxima versão e ele continua no teste local, em "Só no teste". A cópia do teste não muda; se ela não existe, recebe a do pack antes. Sem teste local não há onde deixar a cópia: a confirmação avisa que o arquivo será apagado e se ele volta pelo **Histórico**; quando nenhuma versão salva o guarda como está, o botão é **Apagar do pack**. Com alterações não salvas no arquivo, a ação pede para salvar antes.

**O que não sai por aqui:** a lista mostra do teste local só `config/`, `defaultconfigs/`, `kubejs/`, `scripts/` e os arquivos de opções do jogo na raiz (e as configs de mundo, que não vão para o pack). Os demais arquivos do pack (`servers.dat`, `icon.png`, `openloader/`…) sumiriam da tela ao sair e não teriam como voltar pelo app: neles e nas pastas deles, **Tirar do pack…** e **Marcar como pessoal** não aparecem, e os comandos os recusam.

Busca por nome de arquivo e por conteúdo, na mesma caixa. Arquivos binários (ex.: `servers.dat`) aparecem sem edição na v1.

**Buscar em todas as configs (P0; R5B §2.4):** campo no topo da coluna da esquerda. Procura nos nomes de arquivo, nas chaves, nos valores, nos comentários e (P1) nos rótulos traduzidos de todos os arquivos de `config/`, `defaultconfigs/`, `kubejs/config/` e demais arquivos de texto da origem escolhida, sem diferenciar maiúsculas nem acentos. Os resultados substituem a árvore enquanto a busca está ativa, agrupados por arquivo ("8 resultados em 5 arquivos"), com a chave, o valor e o trecho do comentário; clicar abre o arquivo **já na chave**, no modo em que você estava (formulário ou texto). Filtros, como botões que se ligam e desligam (não são caixas de seleção): "Mudou do padrão" (P1) e "Diferente do pack". O índice se atualiza sozinho quando um arquivo muda.

**Configs pessoais (ADR-0067; decisão P7 do dono):** algumas configs são preferência da pessoa, não do pack.
- **Lista padrão:** `options.txt`, `optionsof.txt`, `optionsshaders.txt`, `config/xaerominimap.txt` e `config/xaeroworldmap.txt`.
- **Onde ficam:** nos dados do Warden, por pack. A cópia **volta para a instância em todo teste** e é guardada de novo quando o jogo fecha. Editar um deles pela origem "teste" também atualiza a cópia.
- **A mais nova vence:** se o arquivo da instância mudou desde a última vez que o Warden o copiou ou guardou (você colou o seu `options.txt` na pasta, ou o Warden caiu com o jogo aberto), ele fica, e é a cópia guardada que se atualiza. Um arquivo apagado, vazio ou estragado recebe a cópia de volta.
- **Só com a cópia guardada:** uma config pessoal que não está no pack nem na instância (marcada antes do primeiro teste, ou depois de recriar a instância) continua na lista, no grupo **Só neste computador**. Ao abri-la, o Warden explica que ela entra no teste local no próximo teste e oferece **Deixar de ser pessoal…** (ADR-0171).
- **O que a lista do teste não mostra** (`servers.dat`, `icon.png`, `openloader/`…) não vira pessoal. Um arquivo desses marcado numa versão anterior continua na lista, em **Só neste computador**, com ou sem a cópia no teste local. Ao abri-lo, o Warden explica que não o mostra ali enquanto ele for pessoal e oferece **Deixar de ser pessoal…**, que o devolve ao pack (ADR-0171).
- **Nunca vão para o pack:** a sincronização do pack com a instância não escreve, não apaga e não pede revisão desses arquivos, e "O que mudou durante o teste" (T15) não os mostra. O teste como servidor (T27) os ignora.
- **Marcar como pessoal** (Detalhes ou menu ⋯ da árvore): acrescenta o arquivo à lista. Se estava no pack, ele sai do pack depois de você confirmar; a cópia guardada é a da instância de teste, ou a do pack se a instância não tem o arquivo. Se a do pack for diferente da guardada e nenhuma versão salva a tiver como está, ela vai para a Lixeira do sistema em vez de ser apagada. **Deixar de ser pessoal…** tira da lista (inclusive um dos padrões) e apaga a cópia guardada; o arquivo continua na instância como "Só no teste" (se só havia a cópia guardada, ela vai para a instância antes de ser apagada) e, para ir aos jogadores, usa **Trazer para o pack**. A exceção é o que a lista do teste não mostra: a confirmação avisa que os jogadores o recebem na próxima versão, e ele volta para o pack com o conteúdo mais novo (se já estiver lá, o do pack fica).
- **Aviso ao abrir um pack que ainda leva uma config pessoal** (por exemplo o `options.txt` que versões antigas do Warden gravavam no pack): "O options.txt agora fica só neste computador." com **Tirar do pack e guardar aqui** (guarda a cópia, a da instância de teste se houver, senão a do pack, e tira o arquivo do pack, com atualização do índice; a do pack que se perderia vai para a Lixeira, como em **Marcar como pessoal**, e, se a Lixeira a recusar, fica no pack e o erro aparece), **Manter no pack** (o arquivo deixa de ser pessoal) e **Agora não** (pergunta de novo na próxima abertura). Nada sai do pack sem você ver. A seção Mods só aparece quando o Warden já sabe se este aviso entra: ao abrir o pack, os dois surgem juntos. Se a conferência falhar, a lista aparece sem o aviso.

**Editor de texto (P0):** realce de sintaxe por extensão (TOML, JSON, JSON5, YAML, `.properties`, `.cfg`, JavaScript, texto), números de linha, buscar e substituir, desfazer. Arquivos acima de 2 MB abrem só para leitura com aviso.

**Salvar (P0):**
- Ctrl+S ou botão. Antes de gravar, mostra as diferenças (pode ser desligado em Configurações).
- Se o arquivo mudou no disco desde que foi aberto: "Este arquivo foi alterado fora do Warden." com **Recarregar** (descarta suas mudanças), **Ver diferenças** e **Sobrescrever**. Se ele virou um arquivo que o Warden não edita (binário, fora do UTF-8 ou acima de 2 MB), só há **Recarregar**, e o aviso manda copiar o que você escreveu antes de recarregar.
- Sair do arquivo com alterações não salvas pede confirmação.
- A gravação preserva tudo o que não foi editado (comentários, ordem, espaços), byte a byte.

**Formulário (P1):** para TOML do Forge/NeoForge, JSON/JSONC, JSON5, `.properties`, `.cfg` do Forge antigo e `options.txt` (este, como config pessoal; ver acima). Mostra as chaves por seção, com os comentários do arquivo como ajuda, faixas e valores permitidos quando o arquivo informa (`#Range`, `#Allowed Values`, `[range: …]`, `Min`/`Max`, `Valid values`, prefixos `B:`/`I:`/`D:`/`S:` do `.cfg`), e controles por tipo (liga/desliga, número com limite, lista de opções, texto, lista, cor). Tipo, faixa e padrão vêm em camadas (R5B §2.2): metadados explícitos do arquivo, tipo pelo valor, frases do comentário ("Defaults to X", marcadas **deduzido**) e o **rótulo do próprio mod**, lido do arquivo de idioma do jar (`pt_br.json` quando existir, senão `en_us.json`), mostrado com a chave real ao lado. Só os valores alterados são gravados. Alternar entre formulário e texto a qualquer momento (dois modos de ver o mesmo arquivo). Só chaves que já existem no arquivo são editadas pelo formulário (acrescentar ou apagar chaves é pelo texto). Arquivo que não volta idêntico na leitura de teste, estruturas muito profundas, arquivos acima de 2 MB e arquivos que não estão em UTF-8 abrem só em texto, com o motivo (ADR-0054); um nó complexo pode ser editado como "trecho em texto".

**Padrão e restaurar (P1; R5B §2.5, camada A):** quando o arquivo informa o padrão (`Default:` do NeoForge, `[default: …]` do Forge antigo), cada chave mostra "padrão: X" (com a origem no tooltip) e uma marca quando o valor é diferente, com **Restaurar padrão**; o arquivo tem **Restaurar o arquivo todo para o padrão** no menu ⋯, sempre com a diferença antes de gravar. Chave sem padrão conhecido não mostra nada (nunca um padrão inventado). Valor fora da faixa informada aparece com erro no próprio campo ("12.0 está fora da faixa 0,0 a 10,0. O Forge troca por 1,0 sem avisar.") e também vira problema antes do teste (T14).

**Avisos contextuais:**
- Arquivo `*-server.toml` em `config/` (Forge/NeoForge 1.13+): "Este tipo de config vale por mundo. Para valer em mundos novos, ele precisa estar em `defaultconfigs/`." (P0) com **Copiar para defaultconfigs/** (P1).
- Arquivos do Forge/NeoForge: "O jogo pode reescrever este arquivo e apagar comentários que você adicionar." No NeoForge, acrescenta: "Valores fora da faixa voltam ao padrão e chaves que o mod não conhece são apagadas quando o jogo abre." (R5B §2.3)
- `options.txt`: é config pessoal (ADR-0067) e fica só neste computador, então não há mais o aviso "Este arquivo substitui as preferências de quem já joga o pack." nem o caminho normal da opção **Não substituir se o jogador já tiver** (`preserve = true`). Um `options.txt` que ainda esteja no pack dispara o aviso de migração acima. Quem marcar **Manter no pack** continua podendo usar a opção (P1).

| CA | Critério |
|---|---|
| CA-T12-01 | Abrir e salvar sem mudanças qualquer arquivo do corpus de configs reais produz bytes idênticos (teste de ida e volta). |
| CA-T12-02 | Mudar um valor pelo formulário num TOML do Forge com comentários altera exatamente uma linha. |
| CA-T12-03 | Editar o arquivo por fora com o editor aberto e salvar no Warden mostra o aviso de alteração externa; nada é gravado sem escolha do usuário. |
| CA-T12-04 | Editar um config da instância durante o teste faz o arquivo aparecer em T15 ao fim do teste. |
| CA-T12-05 | Nenhum arquivo `.bak` ou temporário fica na pasta do pack depois de salvar (inclusive se o app for encerrado à força durante a gravação; teste de falha). |
| CA-T12-06 | Buscar "spawn" num corpus de 500 configs reais devolve os resultados agrupados por arquivo em menos de 200 ms com o índice pronto, encontra "Spawn" e "spawnRate" sem diferenciar maiúsculas, e clicar num resultado abre o arquivo na linha da chave (teste de domínio + componente). |
| CA-T12-07 | Editar um arquivo por fora atualiza os resultados da busca em até 2 s, sem reiniciar o app. |
| CA-T12-08 | (P1) Para um TOML do NeoForge com `# Default:`, `# Range:` e `#Allowed Values`, um `.cfg` do Forge 1.12.2 com `[range: …, default: …]` e um JSON do AutoConfig com a chave de tradução no jar, o formulário mostra o controle certo, a faixa, o padrão (quando há) e o rótulo do jar, com a chave real ao lado (teste com o corpus de configs reais e jars de teste). |
| CA-T12-09 | (P1) "Restaurar padrão" numa chave com padrão no comentário altera só aquela linha; o filtro "Só o que mudou do padrão" mostra exatamente as chaves diferentes do padrão; uma chave sem padrão conhecido nunca aparece como alterada. |
| CA-T12-10 | Com o pack e a instância de teste tendo arquivos diferentes, a árvore mostra os três grupos: "No pack" só com o que está no pack, "Só no teste" com o que só existe na instância e "Só neste computador" (com cadeado) com o `options.txt`; "Do pack" mostra "N configs estão só no teste" com **Ver no teste local**; sem instância de teste só "Do pack" tem arquivos, e ela mostra também "Só neste computador" quando há configs pessoais guardadas, com **Deixar de ser pessoal…** (ADR-0067 e ADR-0171; teste de domínio + componente). |
| CA-T12-11 | **Trazer para o pack** numa chave de um config cujo valor no teste difere do pack grava só aquela linha no arquivo do pack (diff de uma linha), atualiza o índice e não altera as outras chaves nem os comentários. |
| CA-T12-12 | Em **Comparar**, teste e pack aparecem lado a lado; **→** numa chave traz o valor do teste para o pack e **←** volta o valor do pack na instância de teste, só naquela chave. |
| CA-T12-13 | Mudar `renderDistance` no `options.txt` e testar de novo: o valor volta igual na instância em todo teste, o `options.txt` do pack não muda (hash antes e depois) e o arquivo nunca entra na sincronização do pack nem em "O que mudou durante o teste". |
| CA-T12-14 | Abrir um pack que ainda leva `options.txt` mostra o aviso "O options.txt agora fica só neste computador" antes de qualquer mudança: **Agora não** não altera nada e o aviso volta na próxima abertura; **Tirar do pack e guardar aqui** guarda a cópia e tira o arquivo do pack numa transação; **Manter no pack** deixa de tratar o arquivo como pessoal. |
| CA-T12-15 | Com a conferência do aviso das configs pessoais ainda sem resposta, a seção Mods mostra só o carregamento, sem **Adicionar**; quando ela responde, a lista e o aviso aparecem juntos; se ela falha, a lista aparece sem o aviso; ao voltar para Mods com a resposta já lida, a lista aparece sem carregar de novo (teste de componente). |
| CA-T12-16 | Pelo menu da árvore: **Trazer para o pack** e **Tirar do pack…** num arquivo, numa pasta e (só trazer) em "Só no teste" inteiro. Tirar mantém a cópia do teste byte a byte, no próximo teste inclusive; o lote é uma transação só (com um arquivo que falha, o pack e o índice não mudam e o erro diz qual foi), mostra um aviso só e nunca inclui configs pessoais; sem teste local, nada é apagado sem a confirmação que diz isso; um arquivo do pack fora das pastas de configs (`servers.dat` na raiz, `openloader/`) não oferece a ação, e o comando o recusa sem mudar nada (testes de domínio, de comando e de componente, e E2E). |

---

### T13 — Testar (launcher) e console (P0)

**Objetivo:** abrir o Minecraft com o pack em um clique e acompanhar o que acontece.

**Onde:** o botão **▶ Testar** fica no cabeçalho de todas as telas do pack (T05). Ao clicar, a área principal vira a **tela do teste**, que não é uma seção do menu: dá para ir a outras seções com o jogo aberto e voltar pelo mesmo botão ("● Jogo aberto: ver teste").

**Menu ▾ do Testar** (em grupos com título; ESTRUTURA N7):
- **Ver último teste** (resultado, console e o que mudou).
- **Outros testes:** **Testar como o jogador recebe** (P1); **Testar como servidor…** (P1, T27); **Testar com perfil de desempenho** (P1); **Encontrar o mod culpado…** (P1, T25).
- **Perfil do teste** (P1): os perfis, com o atual marcado, e **Ajustes do teste neste computador…** (T11).
- **Instância de teste:** **Abrir pasta da instância de teste**; **Apagar mundos de teste…** (decisão D6), que lista e apaga os do jogo e o do teste com servidor; **Recriar instância de teste…**.

**Fluxo ao clicar em Testar** (indicador de etapas sempre visível):
1. **Verificar o pack (rápido):** roda a passagem rápida do diagnóstico pré-teste (T14), que usa o pack e os dados das APIs. Com erros: diálogo listando os erros, com **Corrigir** (quando houver correção automática), **Testar mesmo assim** e **Cancelar**. Só avisos: segue, com os avisos visíveis na aba Diagnóstico.
2. **Preparar o Minecraft:** baixa a versão do jogo, instala o loader e escolhe/baixa o Java (o mais novo que funciona, T11; ARCHITECTURE §7). Mostra progresso (arquivos e megabytes). Na primeira vez pode levar alguns minutos; o texto avisa isso.
3. **Copiar o pack para o teste** (sincronização): copia/baixa para a instância só o que mudou; remove o que saiu do pack; nunca toca em `saves/`, `screenshots/` e afins. Mods da CurseForge com download bloqueado abrem T20.
4. **Verificação final:** passagem completa do diagnóstico, que lê os próprios arquivos `.jar` (dependências, duplicatas por ID, versão do Java exigida). Erros abrem o mesmo diálogo do passo 1. (1.2) Inclui a checagem de segurança dos jars novos ou alterados (T28) e a leitura dos itens repetidos (T32); um erro de segurança abre o diálogo **sem** "Testar mesmo assim".
5. **Abrir o jogo** com o perfil offline (nome configurado). Num mundo de um jogador, o personagem usa a skin padrão do Steve, de braço largo, em toda versão do Minecraft (ADR-0350); num servidor, a skin padrão sai do nome, escolhida pelo próprio jogo.
6. **Jogo em execução:** console ao vivo; botões **Parar jogo** (confirmação: "O progresso não salvo do mundo pode ser perdido."), **Abrir pasta da instância**, **Editar configs do teste** (abre T12 na origem Instância) e, quando o pack tem KubeJS ou CraftTweaker, **Recarregar scripts** (T26). Acima do console, a **faixa de desempenho** (ver abaixo).
7. **Jogo fechou:** a mesma tela mostra o resultado, com duração ("Fechado normalmente", "Travou" ou "Encerrado por você"), "Abriu em 1 min 42 s" (com a diferença para o último teste de outra versão do pack, quando houver), **Ver console** e **Testar de novo**, e logo abaixo:
   - **O que mudou durante o teste** (T15), quando houver mudanças;
   - se travou: **Por que travou** (diagnóstico pós-crash, T14), com a correção sugerida e, quando a causa não aparecer, **Encontrar o mod culpado** (P1, T25) como ação principal e **✦ Perguntar ao Sculk** (P1);
   - depois de **Testar com perfil de desempenho**: a parte **Desempenho** (ver abaixo);
   - (1.2) quando esta versão passa do critério de "mais pesada" (T33): o aviso **Esta versão está mais pesada**, com os números e **Ver desempenho entre versões**.

**Console:**
- Linhas coloridas por nível (erro, aviso, info, debug), com horário e origem (jogo, Warden).
- Filtros por nível, busca, pausar a rolagem automática, copiar seleção, copiar tudo, salvar em arquivo.
- Mostra até 50.000 linhas na tela; tudo fica gravado no log da sessão.
- Sem tradução das mensagens do jogo (são mostradas como saíram).
- **Mostrar: Linha a linha · Agrupado por mod · Só problemas** (P1; R5A §7.1), seletor no topo do console. Agrupado: uma linha por mod (com link para o item do pack) com erros, avisos e repetições; "Jogo e loader" e "Desconhecido" são grupos próprios. Linhas repetidas viram um item só ("×1.284, primeira às 18:02:16, última às 18:04:51") pela forma da linha (números, coordenadas, UUIDs e caminhos trocados por marcadores). Stack trace é um item só, recolhido, com a primeira linha de mod em destaque. Linhas conhecidas que assustam mas são inofensivas ganham o selo "comum, geralmente inofensivo". "Só problemas" mostra só erros, avisos e stack traces. Nada disso altera o log gravado.
- A origem de cada linha vem, nesta ordem: do jar ou módulo no frame do stack trace, do nome do *handler* do mixin (Fabric), do nome do *logger* e do índice pacote → mod (ARCHITECTURE §9.6).

**Faixa de desempenho** (acima do console, em todo teste): **RAM do processo** e **Abriu em** (tempo até o jogo carregar e até entrar no mundo) são P0; **Memória do jogo** (heap da JVM usada/máxima, com mini-gráfico dos últimos minutos) e **Coletas de memória** (quantidade e tempo; com os coletores ZGC e Shenandoah o rótulo é **Pausas de coleta**, porque é o que a JVM conta) são P1 (ADR-0038). Com Java 25 e os coletores Parallel ou Serial escolhidos nos argumentos, a memória só muda nas coletas e aparece com a legenda "na última coleta"; o perfil padrão do teste usa o G1. Amostra a cada 1 s. Achados automáticos: "O jogo está quase sem memória. Aumente para 8 GB em Ajustes do teste." quando a memória depois das coletas fica acima de 90% do máximo por mais de 1 minuto; "Memória sobrando" (informação) quando nunca passa de 40% com mais de 8 GB configurados. Sem leitura da memória do jogo (argumentos que a desligam, JVM sem esse recurso): a faixa diz o motivo, sem número inventado.

**Testar com perfil de desempenho (P1; R5A §7.2, §7.4):** um teste normal que, além disso, mede o **tempo de carregamento por mod** onde o loader registra (Forge 1.12.2 sempre; Forge e NeoForge modernos com registro detalhado só neste teste; Fabric não tem, e o Warden diz isso) e lê os perfis do spark que você salvar no jogo (`/sparkc profiler stop --save-to-file`). O resultado ganha **Desempenho**: "O que mais demorou para carregar" (com a ressalva de que texturas e mixins não entram na medição), o resumo do perfil do spark (tempo por tick, mods que mais usaram processamento, agrupados pelo jar) e **Abrir no visualizador do spark** (abre o arquivo local no navegador; nada é enviado). No servidor local (T27), o Warden liga e desliga o spark sozinho pelo console do servidor.

**Memória automática:** pack com menos de 100 mods: 4 GB; 100–199: 6 GB; 200 ou mais: 8 GB; nunca acima de 60% da memória do computador; aviso acima de 8 GB em Java 8. Valor manual em Ajustes (T11).

**Regras:**
- Um jogo por vez no Warden inteiro (v1). Clicar em Testar com outro jogo aberto: "Já existe um jogo em execução (pack X)." com **Ir para o teste**.
- Fechar o Warden com o jogo aberto pede confirmação e encerra o jogo.
- Fechar o Warden durante uma gravação no pack não a corta: a janela mostra "Terminando de gravar o pack" e fecha sozinha quando ela termina. As tarefas que podem ser canceladas são canceladas e têm até 5 segundos para parar. Se a gravação passar de 30 segundos, o Warden pergunta entre **Continuar esperando** e **Fechar mesmo assim** (ADR-0122).
- Sem internet e com tudo já baixado, o teste funciona. Se faltar algo, a mensagem lista exatamente o que falta.
- Editar o pack com o jogo aberto é permitido; o cabeçalho avisa "O pack mudou desde o início do teste; as mudanças valem no próximo teste."
- Os mundos de teste ficam na instância e nunca vão para o pack.

**Testar como o jogador recebe (P1; R5B §4.3):** instala o pack do zero, como um jogador, numa instância temporária limpa (sem mundos e sem configs da instância de trabalho), usando o **packwiz-installer-bootstrap real** com o **link do pack**: o bootstrap e o packwiz-installer ficam no cache do Warden com versão e hash fixados, e o teste roda sempre com `--bootstrap-no-update`, para não depender da API do GitHub. Pack ainda não publicado: o Warden serve o pack exportado agora só neste computador (`127.0.0.1`) e avisa que esse é o caminho. Depois de baixar, confere se o `pack.toml` recebido é o da última versão publicada; se não for: "O GitHub ainda está entregando a versão anterior. Tente de novo em alguns minutos." Mods da CurseForge bloqueados para apps de terceiros falham aqui como falhariam para o jogador, e isso vira resultado ("3 mods não baixam sozinhos para os jogadores"). As ferramentas do jogador entram, inclusive o Crash Assistant (decisão D16). Se o jogo travar, a janela do Crash Assistant fica aberta, como para o jogador: a tela do teste avisa que o jogo fechou, e o teste só termina quando você fechar essa janela ou clicar em **Parar jogo** (ADR-0151). Ao final, a instância temporária é apagada e os logs ficam.

**Ferramentas do jogador nos testes normais (decisão D16):** o Crash Assistant não é copiado para a instância de teste nos testes normais nem na busca do culpado; o spark é copiado nos testes normais e desligado na busca do culpado, a menos que esteja entre os suspeitos.

| CA | Critério |
|---|---|
| CA-T13-01 | Para cada combinação da matriz de versões (ROADMAP L-05, que cobre de 1.7.10 à versão mais nova com Forge, NeoForge, Fabric e vanilla), um pack mínimo chega ao menu principal e cria um mundo (teste automatizado em Linux com servidor gráfico virtual + roteiro manual no Windows). |
| CA-T13-02 | "Parar jogo" encerra o processo do jogo e todos os processos filhos em até 5 s. |
| CA-T13-03 | Linhas com acentos no log aparecem corretas no console (sem `Ã©`), em Java 8 e Java 21 no Windows. |
| CA-T13-04 | Remover um mod do pack e testar de novo remove o jar da instância; um mundo criado no teste anterior continua lá. |
| CA-T13-05 | Desligar a internet depois de um teste bem-sucedido e testar de novo funciona. |
| CA-T13-06 | Um crash forçado (pack de teste quebrado) termina com resultado "Travou" e a área "Por que travou" no próprio resultado. |
| CA-T13-07 | Fechar o Warden durante o jogo, após confirmar, não deixa processo `java`/`javaw` órfão. |
| CA-T13-08 | Durante a preparação o botão do cabeçalho mostra "Testando… ver progresso" e, com o jogo aberto, "● Jogo aberto: ver teste"; a partir de qualquer seção do pack, um clique nele leva à tela do teste; "Ver último teste" no menu ▾ abre o resultado da última sessão (teste de componente). |
| CA-T13-09 | Toda sessão grava o pico de RAM do processo e os tempos até carregar e até entrar no mundo (quando entrar); o resultado mostra "Abriu em …" e a diferença para a última sessão de outra versão do pack (teste com jogo simulado que imprime os marcadores). |
| CA-T13-10 | (P1) No Windows, com Java 8, 17, 21 e 25, a memória do jogo lida pelo Warden fica a até 5% do valor do `jstat` de um JDK, medida **com o jogo parado** (programa de teste que aloca e para; em movimento a diferença passa de 5% só pelo atraso entre as duas leituras) (teste de integração na CI Windows, a partir do spike S-R5-2); com `-XX:+PerfDisableSharedMem` nos argumentos, a faixa mostra o motivo e Ajustes do teste oferece remover o argumento. |
| CA-T13-11 | (P1) Um processo de teste que mantém a heap acima de 90% depois das coletas por 70 s gera o aviso de memória quase cheia com o botão para Ajustes do teste; abaixo de 1 minuto, não gera. |
| CA-T13-12 | (P1) No modo Agrupado por mod, um log de teste com 1.284 repetições de `Missing texture for {id}` vira um item "×1.284" atribuído ao mod certo pelo índice de pacotes; um stack trace vira um item recolhido com a primeira linha de mod em destaque; "Só problemas" esconde as linhas de informação (teste de domínio com logs reais e de componente). |
| CA-T13-13 | (P1) "Testar com perfil de desempenho" num pack Forge 1.12.2 mostra o tempo por mod lido das linhas `Bar Step` do `debug.log`, e num Forge 1.20.1 com o registro detalhado ligado só nesse teste; um `.sparkprofile` salvo na instância vira o resumo com os mods que mais usaram processamento, e o arquivo nunca entra em "O que mudou durante o teste" (golden tests com arquivos reais). |
| CA-T13-14 | (P1) "Testar como o jogador recebe" com um pack publicado num servidor local que imita o `raw.githubusercontent.com` instala com o bootstrap real e `--bootstrap-no-update`, sem nenhuma chamada à API do GitHub (servidor simulado contando chamadas); com o `pack.toml` antigo sendo servido, mostra o aviso de versão anterior; um mod da CurseForge bloqueado aparece no resultado como "não baixa sozinho para os jogadores"; o Crash Assistant está na instância temporária. |
| CA-T13-15 | Num teste normal de um pack com o Crash Assistant marcado como ferramenta do jogador, o jar dele não está na instância de teste e o spark está; o `index.toml` do pack continua com os dois (teste de integração da materialização). |
| CA-T13-16 | (P1) Em "Testar como o jogador recebe", um jogo simulado que trava e deixa outro processo aberto (como a janela do Crash Assistant) não encerra esse processo: a tela avisa que o jogo fechou, e a instância temporária continua até a janela fechar, **Parar jogo** ou o cancelamento; o resultado é "Travou" nos três casos. Nos outros testes, o que o jogo abriu é encerrado junto com ele. |
| CA-T13-17 | Pedir para fechar o Warden com uma gravação em curso num pack não encerra o processo antes do fim dela; um segundo clique no X não cria outra espera; a conferência do pack, que só lê, não segura a janela; depois de 30 s aparece a pergunta com **Fechar mesmo assim**; com configs não salvas, a pergunta delas vem antes (teste da espera no Rust e teste de componente). |

---

### T14 — Diagnóstico (P0 determinístico; P1 IA e saúde do pack)

**Objetivo:** encontrar problemas antes de abrir o jogo, explicar por que ele travou e ajudar a achar a causa quando as regras não bastam.

**Camada determinística (P0)** — regras fixas, sem IA, sempre com a evidência que as sustenta:
- **Antes do teste**, em duas passagens — rápida (antes de baixar, com dados do pack e das APIs) e completa (depois de copiar o pack para o teste, lendo os `.jar`) — e também sob demanda pelo botão "Verificar agora" da seção Problemas: loader errado, versão do Minecraft incompatível, versão do loader fora da faixa exigida, dependência obrigatória ausente ou em versão errada, incompatibilidades declaradas, mod duplicado (mesmo ID, mesmo arquivo ou mesmo projeto de duas fontes), dois mods da mesma "categoria exclusiva" (ex.: dois renderizadores), mod só de cliente marcado como "cliente e servidor", Java incompatível, versões beta/alpha, conflitos conhecidos da lista curada, mods obsoletos; P1: valor de config fora da faixa que o próprio arquivo informa ("`maxChunks = 900` está fora da faixa 1–512 e o jogo vai trocar por 64 sem avisar") e **dois mods que alteram o mesmo ponto do jogo** (raio-x de mixins, T07: só aviso, nunca bloqueia o teste). Lista de regras em ARCHITECTURE §9.
- **Depois de um travamento:** lê o resultado do processo, a saída capturada, `logs/latest.log`, `logs/debug.log`, os crash reports novos e os `hs_err_pid*.log` novos, e aplica o catálogo de padrões (dependência faltando, duplicado, falha de Mixin com o mod dono da config de mixin citada, Java errado, falta de memória, driver de vídeo, config corrompida, config resetada pelo NeoForge, mod de cliente no servidor, entre outros). Cada travamento ganha uma **assinatura** (a causa normalizada, sem números de linha nem endereços), usada para agrupar repetições e pela busca do culpado (T25).

**Seção Problemas** (descrição "Saúde do pack, problemas e travamentos", decisão D20; desenho aprovado pelo dono no relatório de bugs nº 1, esboço 1 "Separadas" de `design/bug-01/problemas-e-sculk.html`): cabeçalho com o título, a descrição e **Verificar agora**; embaixo, **duas colunas**: a larga com os **Achados antes do teste** e os **Travamentos**; a da direita (~340 px) com a **Saúde do pack** e o **Desempenho do último teste**. Em larguras pequenas, uma coluna só. Problemas continua sem IA; cada achado, travamento e o desempenho têm um botão que abre uma conversa nova do **Sensor Sculk** (a seção de IA; a IA se chama **Sculk**) já com aquilo como assunto, e nada é enviado antes do consentimento.
1. **Saúde do pack** (P1; R5A §6.2; ADR-0034), no topo da coluna da direita, num painel com o selo "Verificado há pouco": nota de 0 a 100 em fonte pixel, barra de 20 blocos (um a cada 5 pontos), faixa (90–100 Ótimo, 75–89 Bom, 50–74 Atenção, abaixo de 50 Crítico) e **O que tirou pontos**, uma linha por categoria com link para o problema, o mod ou o teste (nomes na interface entre aspas): "Problemas encontrados" (pré-teste: −15 por erro, −3 por aviso; teto −40), "Último teste" (travou −20, não testado depois da última alteração −5, nunca testado −10; teto −25), "Travamentos recentes" (−3 por causa diferente nas últimas 10 sessões; teto −10), "Mods que alteram o mesmo ponto do jogo" (mixins: −4 por sobreposição alta não rebaixada, −1 por média; teto −10; achados de mixin contam só aqui), "Manutenção" (mod sem versão nova há mais de 18 meses para a versão do pack, projeto arquivado, versão alpha ou beta; teto −10), "Download pelos jogadores" (−2 por mod da CurseForge que os jogadores não baixam sozinhos; teto −10), "Desempenho" (tempo de carregamento 50% acima do último teste bom −3; memória abaixo da sugestão −2; teto −5). (1.2) Três categorias novas ou ampliadas: "Segurança" (−20 por arquivo com erro de segurança não resolvido nem confiado, −3 por arquivo com pontos de atenção; teto −40; T28), "Manutenção" passa a contar também arquivo removido (−5) e projeto removido (−3), com o mesmo teto −10 (T29); achados de segurança e de manutenção contam só nas suas categorias, nunca também em "Problemas encontrados"; e "Itens repetidos" (−1 por material com minério de 2 ou mais mods; teto −3; T32); a linha "Desempenho" passa a usar o critério de versão mais pesada da T33 (−3), mantendo "memória abaixo da sugestão" (−2). Texto fixo: "Resumo dos problemas conhecidos. Não garante que o pack funciona." **Ignorar** (decisão D41; ADR-0091): nas categorias dos achados e na "Manutenção", cada motivo é uma linha, e os avisos permanentes sobre o pack têm o botão **Ignorar** ali mesmo: achado com gravidade aviso ou informação (o mesmo "Ignorar neste pack" da lista de achados: ignorar num lugar vale no outro) e "sem versão nova há N meses". Erro se ignora só na linha dele em **Achados antes do teste**, porque ignorá-lo destrava o teste; "Último teste", "Travamentos recentes" e "Desempenho" não se ignoram: resolvem-se testando de novo. O que foi ignorado não tira pontos e vai para o grupo recolhido **Ignorados por você (N)**, embaixo da lista, riscado, com "(ignorado por você)", os pontos que tiraria e **Voltar a contar**. A nota é recalculada na hora, e o aviso rápido diz a nota de antes e a de depois, com **Desfazer** ao ignorar. A mesma nota aparece em Meus packs (T02; decisão D24).
1a. **Verificações do pack** (1.2; ESTRUTURA §14), logo abaixo da saúde: uma linha por verificação, com o resultado em ícone e palavra e o link para a página de detalhe: **Segurança dos mods** (T28), **Manutenção dos mods** (T29) e **Itens repetidos entre mods** (T32, sempre como conselho). Os achados de segurança e de manutenção também entram na lista de achados abaixo, com a gravidade de cada um.
2. **Achados antes do teste** (o pré-teste), num painel com os contadores na barra, em linhas agrupadas por gravidade: **Erro** (bloqueia o teste por padrão), **Aviso**, **Informação**, com contador no menu. Cada linha tem o ícone da gravidade, o título, o que fazer, a evidência em mono, os botões de correção, **✦ Perguntar ao Sculk** (conversa nova "só o pack", com o achado em "Contar algo") e **Ignorar neste pack**. Itens com problema também ganham a marca na lista de Mods (T06).
3. **Travamentos** (P0; R5A §7.5; 1.2: também os de jogadores, com a coluna **Origem** e o botão **Analisar travamento de um jogador…**, T30): uma linha por assinatura, com a causa em linguagem simples, quantas vezes travou, quando foi a última, em que versões do pack ("1.4.1 a 1.4.2"), a situação ("Causa encontrada", "Causa não encontrada", "Não voltou a acontecer desde a 1.4.4") o selo da situação e as ações **Ver o que causou**, **Encontrar o mod culpado** (P1, T25) e, com o Sculk (P1), **Abrir a conversa com o Sculk** quando já há conversa ligada àquela causa (pela assinatura) ou **✦ Conversar com o Sculk** quando não há. **Ver as N vezes** mostra as sessões daquela causa. Sessões que fecharam normalmente são podadas (as últimas 30 ficam); sessões que travaram ficam até 500 MB por pack, com aviso antes de apagar.
4. **Desempenho do último teste** (relatório de bugs nº 1), abaixo da saúde: do último teste que **chegou a carregar**, com a data, o **tempo para abrir** com a variação para a última versão testada ("+24% que na 0.1.1"), **até entrar no mundo**, a **memória máxima** do jogo ("5,8 de 6 GB", com "no limite" quando ficou sem folga, `W_LOW_HEAP`; sem a leitura da memória do jogo, o pico de RAM do processo) e o **tempo por tick (spark)** quando o teste salvou um perfil do spark (T13). Quando o critério de "mais pesada" da T33 se cumpre entre a versão do último teste e a anterior com testes comparáveis, o aviso "A versão 0.1.2 abre 24% mais lenta que a 0.1.1 (1 min 48 s contra 1 min 27 s), neste computador e com o mesmo perfil de teste." (memória e tick com frases próprias); com menos de 2 testes comparáveis em alguma das duas, "Poucos testes para comparar com a 0.1.1. Teste de novo para confirmar." Com um perfil do spark, **Mods que mais usaram processamento (spark)** (os 5 primeiros, com barra e %); sem, "Sem perfil do spark neste teste." Rodapé: **Ver o resultado do teste** e, quando ficou mais lento (critério da T33 ou abriu mais devagar que a última versão), **✦ Perguntar ao Sculk por que ficou mais lento** (conversa nova sobre a sessão, sintoma "Está lento", com o aviso em "Contar algo"). Sem teste que carregou: "Ainda não há teste que chegou a carregar." O link **Ver desempenho entre versões** do esboço entra com a página da T33 (W-10, 1.2).

**Cada achado:** título em linguagem simples, explicação, itens envolvidos (com link para o item), evidência ("O arquivo fabric.mod.json do Sodium declara incompatibilidade com o OptiFine" ou o trecho do log com número da linha) e, quando houver, botões de correção (**Adicionar dependência X**, **Remover Y**, **Mudar lado para Só cliente**, **Atualizar Z**, **Restaurar padrão**). Correções passam pelos fluxos normais, com confirmação. "Ignorar este aviso neste pack" (P1; gravado em `.warden/`); o aviso ignorado que depois vira erro volta a aparecer e a barrar o teste. Os achados de um travamento aparecem no resultado do teste ("Por que travou", T13). Sem conclusão: "Não encontramos a causa automaticamente." com **Encontrar o mod culpado** (P1), **Perguntar ao Sculk** (P1) e **Abrir crash report**.

**Sensor Sculk (P1; IA com ferramentas pelo provedor escolhido: Gemini, padrão, OpenAI ou Claude; ADR-0030, ADR-0060, ADR-0064, decisões D17 e D40):** a seção de IA do pack se chama **Sensor Sculk** e a IA dentro do app se chama **Sculk** (relatório de bugs nº 1 do dono; protótipo aprovado `design/bug-01/sensor-sculk.html`, versão 2).
- **Onde:** seção própria do pack, **Sensor Sculk** (descrição "Conversar com o Sculk sobre um problema do pack"), e os botões **Perguntar ao Sculk** (resultado de um travamento) e **Conversar com o Sculk** (Problemas → Travamentos), que abrem uma conversa nova já com aquele travamento. O ícone ✦ marca tudo o que é IA, e só isso.
- **Na seção** ("Clássico de desktop", na área inteira ao lado do menu do pack, que fica aberto como nas outras seções; pedido do dono de 25/12/2026, ADR-0180): no topo, o cabeçalho da tela, com o que ela faz e **Nova conversa** à direita; à esquerda, a coluna **Conversas**, com a busca ("Buscar nas conversas", sem diferenciar acentos), os grupos por data (Hoje, Ontem, Esta semana, Antes) e, em cada conversa, o título (a causa provável, quando houver), o que foi analisado e o selo com ícone e palavra: **Lendo**, **Respondida**, **Esperando você** (há proposta esperando a decisão), **Aplicada** (alguma proposta aplicada e nenhuma esperando), **Parou com erro** ou **Sem resposta**; no rodapé, o provedor das conversas novas, onde está a chave e **Mudar em Configurações**. No meio, a conversa aberta ou a **Nova conversa**: o que está acontecendo (Trava ao abrir o jogo / Trava ao entrar no mundo / Está lento / Outra coisa, em botões que funcionam como rádios; **Começar conversa** fica indisponível, com a dica, até escolher), o que analisar ("Começar pelo": o **último travamento**, padrão; **outro teste**; **um log ou crash report do computador**; ou **só o pack**, sem log), o campo opcional "Conte o que aconteceu", **Como procurar** (abaixo) com o provedor e o modelo, e **Começar conversa**, que abre o consentimento. À direita, a gaveta **Detalhes** (recolhível, fecha com Esc; na janela estreita, ocupa o lugar da lista de conversas enquanto está aberta): **Serviço e uso** (provedor, modelo, quantas respostas usaram o modelo mais leve, o modo das perguntas ou "Não se aplica ao Gemini", tokens contados pelo provedor, pedidos, quando começou), **O Sculk pode ler**, **Tudo o que foi enviado** (o texto inicial, cada pergunta e cada consulta, com o tamanho e o total; um clique leva ao bloco na conversa), **Avisos desta conversa** (o pack mudou, a troca para o modelo mais leve, o plano gratuito do Gemini; o número de avisos aparece no botão Detalhes) e **Apagar esta conversa**, com a confirmação no próprio rodapé. O provedor padrão é o Gemini; em Configurações dá para trocar para a OpenAI ou o Claude, cada um com a sua chave (ADR-0060). As conversas ficam nos dados do Warden, por pack, nunca na pasta do pack.
- **Como procurar, a cada pergunta** (decisão do dono P12; ADR-0064): no Claude e na OpenAI, a Nova conversa e a barra do campo de pergunta têm **Procurar rápido | Procurar a fundo**. "Procurar rápido" usa o modelo estável mais econômico do provedor e menos consultas por pergunta (4 rodadas); "Procurar a fundo" usa o modelo estável mais forte da faixa barata e mais consultas (8 rodadas). A conversa grava o modo e o modelo de cada pergunta e a gaveta Detalhes mostra. No **Gemini não há escolha** e o seletor não aparece: toda pergunta usa o modelo mais forte que o plano gratuito da API permite, o "Flash" estável mais novo (o "Pro" não tem plano gratuito), com o aviso de que no plano gratuito ele permite poucas conversas por dia; quando o limite diário dele acaba no meio de uma pergunta, o Warden troca sozinho para o "Flash-Lite" estável mais novo **só naquela pergunta** e a resposta mostra "O limite diário do modelo mais forte acabou; esta resposta usou o mais leve." (ADR-0060, complemento de 19/10/2026). Do mesmo jeito, quando o modelo mais forte não responde a um pedido no tempo-limite (120 s), ou quando a pergunta já passou de 3 minutos somando os pedidos, ela segue no "Flash-Lite", com "O modelo mais forte demorou demais para responder; esta resposta usou o mais leve." (D-15b; ADR-0074). Também segue nele quando o modelo mais forte continua sobrecarregado ou no limite por minuto depois das novas tentativas, com "O modelo mais forte estava sobrecarregado; esta resposta usou o mais leve." ou "O modelo mais forte continuou no limite por minuto; esta resposta usou o mais leve." (ADR-0090). O modelo não é mais escolhido em Configurações (a opção "Análise mais cuidadosa" da ADR-0055 saiu); Configurações só informa os modelos de cada modo. Nenhum nome de modelo fica fixo no app: cada provedor escolhe pela lista de modelos da conta.

1. **Consentimento, uma vez por conversa** (não existe "não perguntar de novo" entre conversas): o diálogo "Começar uma conversa com o Sculk?" lista **o que o Sculk poderá consultar**, com a marca **Sempre** no que não dá para desmarcar: informações do pack e lista de mods; os problemas que o Warden já encontrou; logs e crash reports dos seus testes, sempre sem dados pessoais (nome de usuário do Windows nos caminhos, nome do jogador, UUID, IPs, e-mails, nome do computador, qualquer coisa com cara de chave ou token); **medidas de desempenho dos testes** (tempo para abrir e para entrar no mundo, pico de memória, o perfil de desempenho quando houver e a comparação entre versões; o computador aparece só como um código). Desmarcáveis: **configs do pack** (caixa marcada) e **procurar problemas parecidos nas páginas dos mods no GitHub** (caixa marcada), enviando ao GitHub só o nome do mod e palavras do erro, nunca o log. Mostra o **texto inicial exato**, já redigido, rolável, com **Copiar**; para quem vai (o provedor e o modelo); o tamanho; o custo (no Gemini, o de uma conversa típica; na OpenAI e no Claude, que o uso é cobrado na chave); e, só no Gemini, que no plano gratuito o Google pode usar o conteúdo enviado e pessoas podem lê-lo. Texto fixo: "Cada coisa que o Sculk consultar aparece na conversa. Nada muda no pack sem você clicar em Aplicar." Botões **Cancelar** e **✦ Enviar e começar**.
2. **A conversa:** "Conversa sobre o travamento de 03/10 às 21:10" no começo; as suas mensagens num balão à direita, a primeira com o **Texto inicial** recolhido (byte a byte, com Copiar); a resposta do Sculk **sem caixa**, só com o fio à esquerda. Cada resposta começa pelo bloco recolhido **O Sculk consultou N coisas · X KB enviados**; cada consulta é uma linha **Enviado ao Sculk: trecho do latest.log, linhas 1.200–1.260** (e, dentro dela, **Enviado ao GitHub: busca de issues no Supplementaries com 'NullPointerException travel'**, quando houver), que, aberta, mostra o pedido do Sculk e byte a byte o que foi enviado. Enquanto o Sculk lê: "Sculk lendo… N s", com as consultas já feitas e a espera visível. A resposta traz as **afirmações com evidência**: cada evidência é um selo clicável que abre e destaca a consulta de onde veio o trecho (log, crash report, metadado do jar, config, issue, changelog, desempenho); afirmação cuja evidência não confere aparece riscada, **não verificado**. O selo diz **de onde veio o trecho**, não que a conclusão está certa: a dica diz "Este trecho existe no que foi enviado ao Sculk (log, linha 1.234). Confira se ele sustenta a frase." Uma evidência que é só uma linha de chat do jogo (mensagem escrita por um jogador) ganha o selo **baseado em mensagem de jogador** e não conta como prova sozinha. Rodapé de cada resposta: "O Sculk pode errar. Confira antes de mudar o pack." e o medidor **Confiança: baixa, média ou alta**, calculado pelo Warden a partir das evidências conferidas, nunca copiado da confiança que a IA declara. "Não sei" é resposta válida: quando as evidências não bastam, o Sculk diz isso e sugere **Encontrar o mod culpado**. O campo de pergunta fica fixo embaixo: **Enter** envia, **Shift+Enter** quebra a linha; na barra, **Procurar rápido | Procurar a fundo** à esquerda (só Claude e OpenAI) e **Enviar** à direita, sem linha de modelo ou de pedidos (eles ficam em Detalhes).
3. **Propostas:** qualquer mudança sugerida pelo Sculk (adicionar, remover ou atualizar um item, trocar de versão, mudar o lado, editar uma chave de config, mudar memória ou Java do teste, testar de novo, começar a busca do culpado) aparece, depois das afirmações, como um **cartão de proposta** ("1 proposta", "2 propostas") com a evidência que a justifica, **Aplicar** e **Descartar**. Aplicar mostra a diferença exata e passa pelos fluxos normais (dependências, diferença antes de salvar) e cria ponto de segurança quando muda o pack. Proposta sem evidência é recusada pelo Warden e nem aparece.
4. **Continuar uma conversa antiga:** se o pack mudou desde então, o aviso "O pack mudou desde o começo da conversa: 3 mods foram atualizados…" entra em **Avisos desta conversa** (o botão Detalhes mostra o número), com **Começar nova conversa**.
5. O provedor da conversa nova é o 1º da ordem de preferência com a chave funcionando (T21 → Sensor Sculk; ADR-0070). Sem nenhum provedor com chave funcionando: "Falta a chave do Gemini" (com o nome do 1º da ordem) e **Abrir Configurações**. Cota esgotada, tempo esgotado ou resposta inválida: a mensagem diz o que aconteceu, nada muda no pack e a conversa continua guardada.
6. **Plano gratuito é o caso comum** (ADR-0055): os pedidos da conversa aparecem em Detalhes; no limite por minuto, a conversa espera sozinha com "Aguardando o limite por minuto do plano gratuito…"; no limite diário, o Gemini troca uma vez para o modelo mais leve (item acima); acabando também o dele (ou sem modelo mais leve), "O limite diário do plano gratuito do Gemini acabou, também no modelo mais leve. Tente de novo mais tarde: o limite volta a cada dia.", sem prometer horário. Instabilidade passageira do Google ("modelo sobrecarregado") é tentada de novo sozinha e, se continuar, a pergunta segue no modelo mais leve; só vira erro se ele também não atender (ADR-0090). O aviso de plano gratuito existe só no Gemini; na OpenAI e no Claude, os limites aparecem como limite da conta, sem falar em plano gratuito.
7. **Conversa presa ao provedor** (ADR-0060): cada conversa guarda o provedor em que começou e continua nele, mesmo depois de trocar o provedor em Configurações; cada pergunta guarda o seu modo e o seu modelo (ADR-0064). Ela continua abrindo como estava; para perguntar de novo, o Warden usa a chave do provedor da conversa e, sem ela, diz qual chave falta, com **Abrir Configurações**. As conversas gravadas antes dos vários provedores (só Gemini) e antes do modo por pergunta abrem iguais e continuam no modelo em que começaram.
8. **Analisar um log sem pack** (P1; pedido do dono, ROADMAP D-19): em **Meus packs**, o botão **✦ Analisar um log** abre a página "Analisar um log", fora de qualquer pack, na mesma linguagem do Sensor Sculk (o cabeçalho com **Nova conversa**, conversas à esquerda, a conversa ou a nova análise no meio, Detalhes à direita). A pessoa escolhe o sintoma, **um log ou crash report do computador** ou **um link colado** (mclo.gs ou pastebin), conta o que aconteceu se quiser, escolhe como procurar (Claude e OpenAI) e passa pelo mesmo consentimento. O Warden baixa só o texto puro do link (`api.mclo.gs/1/raw/<id>`, `pastebin.com/raw/<id>`), só por HTTPS, com tempo-limite de 30 s e até 20 MB (acima disso, fica o fim do texto), e o texto passa pela mesma redação antes de aparecer no consentimento. Outros sites: "O Warden só abre links do mclo.gs e do pastebin. Escolha o arquivo do log ou cole um link de um desses sites."; o hastebin.com: "O hastebin exige uma chave para ler os textos, então o Warden não aceita links dele. Peça o link do mclo.gs ou o arquivo." Sem pack, o Sculk só lê o log e, com a permissão, procura issues no GitHub; não há propostas nem "Encontrar o mod culpado". As conversas sem pack ficam nos dados do Warden (`ai/_sem-pack/`) e aparecem na coluna de conversas da mesma página, para continuar ou apagar.
9. **Desempenho para o Sculk** (pedido do dono, bug-01): o Sculk lê, pelas ferramentas `get_test_performance` e `get_performance_profile`, o que o Warden já grava de cada teste (ARCHITECTURE §21.6: tempo para abrir e para entrar no mundo, pico de RAM, memória do jogo depois das coletas, perfil do teste, impressão do computador reduzida a um código, primeira abertura), a **comparação entre versões** pelo critério de "mais pesada" da T33 e, quando o teste foi feito com **Testar com perfil de desempenho** (T13), o tempo de carregamento por mod e o resumo do spark (tempo por tick, pior 5%, mods que mais processam). Cada item vai com o seu `id` para virar evidência, passa pela redação e aparece byte a byte no bloco da consulta. Para lentidão ou carregamento demorado, o Sculk consulta o desempenho antes de concluir.

| CA | Critério |
|---|---|
| CA-T14-01 | Cada pack de teste propositalmente quebrado (dependência faltando, jar Fabric no Forge, mod duplicado, mod que exige Java 21 em pack de Java 17, OptiFine com Sodium) gera o achado esperado antes do teste, com evidência. |
| CA-T14-02 | Cada log real do corpus de crashes (`crates/warden-diagnostics/tests/corpus/`) gera o diagnóstico esperado, com a linha de evidência correta. |
| CA-T14-03 | O texto inicial mostrado no consentimento e o conteúdo de cada bloco "Enviado ao Sculk" são byte a byte o que foi enviado ao Gemini, e cada bloco "Enviado ao GitHub" é byte a byte a consulta enviada ao GitHub (teste com servidores simulados). |
| CA-T14-04 | Num log contendo `C:\Users\Maria\AppData`, o nome do jogador, um IPv4 e uma string `$2a$10$...`, nenhum desses valores aparece no texto enviado. |
| CA-T14-05 | Cancelar o consentimento não faz nenhuma requisição de rede. |
| CA-T14-06 | Uma conversa sobre um log escolhido no computador passa pela mesma redação e pelo mesmo consentimento; a conversa aparece em "Conversas" depois de reiniciar o app, e nenhum arquivo é criado ou alterado na pasta do pack (teste com servidor simulado e hash da pasta antes/depois). |
| CA-T14-07 | (P1) A nota de saúde de um pack de teste com 2 erros, 1 aviso, o último teste travado, 2 causas de travamento diferentes nas últimas 10 sessões, 1 sobreposição alta de mixin e 2 mods da CurseForge bloqueados é 33 (Crítico), com as linhas de "O que tirou pontos" na ordem da tabela; acrescentar um problema nunca aumenta a nota (teste de propriedade); ignorar um aviso devolve os pontos dele. |
| CA-T14-08 | Dois travamentos com a mesma causa e números diferentes (linha do log, endereço de memória, coordenadas) geram a mesma assinatura e aparecem como uma linha "Travou 2 vezes"; causas diferentes geram linhas diferentes; as versões do pack de cada sessão aparecem na linha (teste de domínio com logs reais). |
| CA-T14-09 | (P1) Um pack com dois mods que fazem `@Redirect` no mesmo ponto gera o aviso "alteram o mesmo ponto do jogo" com a evidência (configs de mixin e ponto); o aviso nunca bloqueia o Testar; um travamento cuja pilha cita a config de mixin de um deles sobe o risco para alto e cita a linha do log. |
| CA-T14-10 | (P1) Um TOML do NeoForge com `maxChunks = 900` e `#Range: 1 ~ 512` gera o aviso de faixa antes do teste com **Restaurar padrão**; a linha `Incorrect key … was corrected from … to its default` no log vira o achado "o jogo trocou um valor da sua config pelo padrão". |
| CA-T14-11 | (P1) Com um servidor do Gemini simulado que responde uma afirmação citando um trecho que não existe no resultado da ferramenta, a afirmação aparece marcada "não verificado"; um mod citado que não existe no pack nem na API não vira link nem proposta; uma proposta sem evidência não aparece. |
| CA-T14-12 | (P1) Uma proposta "editar `config/x.toml`, chave `a`, para 2" não altera nada até o clique em **Aplicar**; Aplicar mostra a diferença, grava só aquela linha e cria ponto de segurança; **Descartar** não grava nada (teste com servidor simulado e hash da pasta). |
| CA-T14-13 | (P1) Com a busca no GitHub permitida, a consulta enviada ao GitHub contém só `repo:<dono>/<repo>` e as palavras do erro (nenhuma linha de log, caminho ou nome do jogador); com a caixa desmarcada, nenhuma requisição vai ao GitHub; com a caixa de configs desmarcada, a ferramenta de configs devolve "não permitido nesta conversa" e nada de config é enviado (servidores simulados). |
| CA-T14-14 | (P1) O laço de ferramentas para em 8 rodadas por pergunta e pede a resposta final sem ferramentas; as *thought signatures* das respostas do modelo são reenviadas intactas (teste com servidor simulado que recusa histórico alterado, como a API real). |
| CA-T14-15 | (P1) Continuar uma conversa depois de atualizar 3 mods mostra o aviso de que o pack mudou e a opção de começar outra; apagar uma conversa remove o arquivo dela dos dados do Warden. |
| CA-T14-16 | (1.2) Num pack de teste com 1 arquivo com sinal conhecido, 1 arquivo local com pontos de atenção, 1 "Arquivo removido" e 2 materiais com minério repetido, a saúde tira 20 + 3 em "Segurança", 5 em "Manutenção" e 2 em "Itens repetidos", e nenhum desses achados desconta também em "Problemas encontrados"; confiar no arquivo devolve os 20 pontos (teste de domínio da nota). |
| CA-T14-17 | (1.2) O painel Verificações do pack mostra as três linhas com o resultado em ícone e palavra e leva às páginas T28, T29 e T32; a linha "Itens repetidos" nunca usa a gravidade de erro ou aviso (teste de componente). |
| CA-T14-18 | (P1) Com o servidor simulado do Gemini: a resposta final chega pela ferramenta `responder`; uma resposta em texto ou o estouro das 8 rodadas leva à requisição de reserva sem ferramentas (`NONE` + `responseFormat`); 503 e tempo-limite são repetidos até 4 vezes (com um modelo mais leve conhecido, vale o CA-T14-25); `MALFORMED_FUNCTION_CALL`, texto vazio e resposta final vazia, até 2 vezes, sem alterar o histórico; o 429 por minuto mostra a espera e continua; o 429 diário para com a mensagem sem horário (teste com os corpos reais gravados no S-R5-4). |
| CA-T14-19 | (P1) Uma afirmação cuja única evidência é uma linha de chat do log aparece com o selo "baseado em mensagem de jogador", não como verificada; o medidor de confiança não sobe quando o modelo declara confiança "alta" sem evidência conferida (teste de componente e de domínio). |
| CA-T14-20 | (P1) Com os servidores simulados dos três provedores, escolher o provedor em Configurações faz a próxima conversa nova usar aquele provedor e a chave dele; o consentimento mostra o nome do provedor e o modelo; nenhuma requisição vai a outro provedor (ADR-0060). |
| CA-T14-21 | (P1) Mudar a ordem dos provedores (ou o provedor das conversas novas) não muda o provedor nem o modelo de uma conversa já começada: ela continua abrindo igual, e perguntar de novo sem a chave do provedor dela mostra qual chave falta (`AI_PROVIDER_KEY_MISSING`), sem nenhuma requisição de rede. |
| CA-T14-22 | (P1) Uma conversa gravada no formato antigo (só Gemini) abre com as mesmas perguntas, consultas e respostas e continua com o Gemini; para a mesma conversa, o corpo enviado ao Gemini é byte a byte o de antes dos vários provedores (teste com conversa e corpos gravados das fixtures reais). |
| CA-T14-23 | (P1) Com o servidor simulado de cada provedor: o laço completa uma conversa com chamadas de ferramenta e a resposta final pela `responder` forçada; o estouro das 8 rodadas leva à reserva sem ferramentas; temporário, limite por minuto, cota esgotada, chave inválida e resposta malformada seguem os números da ADR-0055; cada bloco "Enviado ao Sculk" é byte a byte o que foi para aquele provedor; o que o provedor exige devolver igual (as *thought signatures* do Gemini, os blocos de raciocínio do Claude) volta intacto (simulado que recusa histórico alterado). |
| CA-T14-25 | (P1) Com o servidor simulado do Gemini e a lista de modelos com Flash, Flash-Lite e Pro: toda pergunta usa o Flash estável mais novo, com qualquer modo pedido (no Gemini não há escolha, ADR-0064); o 429 diário do Flash no meio de uma pergunta repete a mesma requisição com o Flash-Lite estável mais novo, sem espera, só naquela pergunta, e a pergunta guarda a troca (`fallbackModel`) para a tela avisar; a próxima pergunta volta ao Flash; o 429 diário do Flash-Lite para com a mensagem sem horário (ADR-0060, complemento de 19/10/2026). A sobrecarga (500, 502, 503 ou 504) e o limite por minuto do Flash que continuam depois das 4 novas tentativas também passam a mesma requisição para o Flash-Lite, só naquela pergunta, e a tela mostra o motivo; com o Flash-Lite conhecido, a nova tentativa que só sairia depois dos 3 minutos da pergunta não é feita e a troca acontece na hora (ADR-0090). |
| CA-T14-24 | (P1) O aviso de plano gratuito (no consentimento e na espera do limite por minuto) aparece só com o Gemini; com a OpenAI e o Claude, o consentimento diz que o uso é cobrado na chave e as mensagens de limite não falam em plano gratuito (teste de componente). |
| CA-T14-26 | (P1) Em Meus packs, **✦ Analisar um log** abre a análise sem pack; `https://mclo.gs/<id>` vira o pedido a `api.mclo.gs/1/raw/<id>` e `https://pastebin.com/<id>` a `pastebin.com/raw/<id>`; `http://`, um site fora da lista e o hastebin.com mostram as frases próprias sem nenhuma requisição (teste de domínio, servidor simulado e teste de componente). |
| CA-T14-27 | (P1) O texto baixado de um link passa pela mesma redação dos logs antes do consentimento: num log com `C:\Users\Maria\AppData`, o nome do jogador, um IPv4 e uma string `$2a$10$...`, nenhum desses valores aparece no texto inicial nem no que vai à IA; um texto acima do teto fica só com o fim (e o texto inicial diz isso); um site que não responde no tempo-limite dá o erro de tempo esgotado, sem conversa criada (servidor simulado). |
| CA-T14-28 | (P1) Ao abrir um link, o único pedido à rede com o log é o do texto ao site do link: o link não vai à IA, nada do log sai antes de **✦ Enviar e começar**, e cancelar o consentimento não manda nada à IA (servidor simulado). |
| CA-T14-29 | (P1) A conversa sem pack declara só as ferramentas de ler o log e a busca de issues no GitHub (esta só com a permissão); nenhuma ferramenta do pack nem de proposta; a resposta não mostra cartões de proposta nem **Encontrar o mod culpado** (teste de domínio e de componente). |
| CA-T14-30 | (P1) A conversa sem pack fica em `ai/_sem-pack/<ULID>.json` nos dados do Warden, aparece na coluna de conversas de "Analisar um log" depois de reiniciar o app, reabre com as mesmas perguntas e respostas e pode ser apagada; nenhum pack é criado ou alterado (teste com servidor simulado e E2E `ai-sem-pack.e2e.ts`). |
| CA-T14-31 | (P1) Modo por pergunta (ADR-0064): no Claude e na OpenAI, "Procurar rápido" manda a pergunta no modelo mais econômico da lista da chave e para em 4 rodadas, e "Procurar a fundo" no modelo mais forte, com até 8; a conversa grava o modo e o modelo de cada pergunta e a gaveta Detalhes mostra; no Gemini o seletor não aparece e toda pergunta usa o Flash; um `ai/settings.json` e conversas de antes (com a escolha fixa `tier`/`tiers`) continuam abrindo, e o arquivo perde a escolha fixa na próxima gravação (servidor simulado do Claude, teste de componente e de domínio). |
| CA-T14-32 | (P1) Com o servidor simulado: numa conversa sobre lentidão, o Sculk chama a ferramenta de desempenho; o bloco da consulta mostra byte a byte os itens `perf:<sessão>` (tempos, picos de memória, perfil do teste, o computador só como código) e a comparação entre versões pelo critério da T33; uma afirmação que cita um desses itens sai verificada; o perfil de desempenho da sessão (tempo por mod e resumo do spark) vem pela outra ferramenta; nada de caminho pessoal ou nome do jogador sai no texto, e o consentimento lista "Medidas de desempenho dos testes" (teste de domínio e de componente). |
| CA-T14-33 | (P1) No cartão Saúde do pack, **Ignorar** aparece só nos motivos ignoráveis (não em erro, "Último teste", "Travamentos recentes" nem "Desempenho"); ignorar "sem versão nova há 22 meses" devolve os pontos na hora, mostra um aviso rápido só, com a nota de antes, a de depois e **Desfazer**, e põe o motivo em **Ignorados por você**; **Voltar a contar** devolve exatamente a nota anterior; ignorar um achado pelo cartão ou pela lista de achados dá no mesmo; a escolha fica no pack e vale depois de reabrir o app; ignorar nunca diminui a nota (testes de domínio, de propriedade e de componente, e E2E `saude.e2e.ts`). |

---

### T15 — O que mudou durante o teste (P0)

**Objetivo:** trazer para o pack o que você ajustou durante o jogo, sem trazer lixo.

**Onde:** no próprio resultado do teste (T13), na área **O que mudou durante o teste**, não numa tela separada.

**Como funciona:** antes de abrir o jogo, o Warden tira uma "foto" (linha de base) da instância. Depois que o jogo fecha, compara e mostra só o que mudou, separando mudança real de simples reformatação (o jogo costuma reescrever arquivos sem mudar valores).

**Grupos:**

| Grupo | Exemplos | Pré-seleção |
|---|---|---|
| Configs alterados que vieram do pack, inclusive os ajustes de shader (`shaderpacks/<shader>.txt`) | `config/sodium-options.json`, `shaderpacks/BSL.zip.txt` | marcado |
| Configs pessoais (`options.txt`, `optionsof.txt`, `optionsshaders.txt`, minimapa Xaero) | `renderDistance`, teclas `key_*`, `lang`, `guiScale` | nunca aparecem como candidatos: ficam só neste computador e voltam em todo teste (T12, ADR-0067) |
| Arquivos novos gerados pelo jogo/mods | configs criados na primeira execução, ajustes de um shader que não vieram do pack | desmarcado, grupo recolhido |
| Configs de mundo (`saves/<mundo>/serverconfig/`) | `create-server.toml` | desmarcado; destino proposto: `defaultconfigs/`. A mesma config em dois mundos tem um destino só: marcar uma desmarca a outra |
| Mods colocados/removidos manualmente na pasta da instância | um `.jar` novo em `mods/` | nunca copiado; o Warden identifica pelo hash e oferece **Adicionar ao pack** pelo fluxo normal (T08) |
| Resource packs e shaders novos | `resourcepacks/x.zip` | desmarcado; oferece adicionar pelo fluxo normal |
| Datapacks em mundos | `saves/<mundo>/datapacks/` | só informativo na v1 |

Sempre ignorados: `logs/`, `crash-reports/`, `saves/` (exceto serverconfig acima), `screenshots/`, caches de mods e do loader, dados de minimapa, `usercache.json`, os perfis do spark (`config/spark/*.sparkprofile`, `*.sparkheap`, `tmp*`), o token do servidor web do KubeJS (`kubejs/config/web_server.json`), as tipagens e pastas de editor criadas pelo ProbeJS (`.probe/`, `.vscode/`, `local/kubejs/`) e a lista completa em ARCHITECTURE §8.4 (decisão D21). Scripts KubeJS e CraftTweaker alterados durante o teste aparecem como configs (T26).

**Cada arquivo:** diferença por valor (chave: antes → depois) e **Ver diferença de texto**.

**Conflito:** se o mesmo arquivo também mudou no pack desde o início do teste (ou o teste já começou com uma versão antiga dele, ou o jogo criou um arquivo que também foi posto no pack), mostra as três versões (início do teste, pack agora, instância agora) com **Manter a do pack**, **Usar a da instância** e **Editar e combinar** (desligado quando o arquivo não é texto). No `options.txt`, trazido opção a opção, a opção começa desmarcada, com o valor do pack à vista, quando o pack tem para ela um valor diferente do que o teste tinha no início (o teste começou com uma versão antiga do arquivo, ou ele foi posto no pack com o jogo aberto) ou quando ela mudou no pack durante o teste. A opção apagada no pack durante o teste também começa desmarcada, com um aviso.

**Ações:** **Trazer selecionados para o pack** (grava, atualiza o índice e confirma onde as mudanças foram parar: "aparecem em Alterações não salvas", com **Salvar versão** e **Continuar editando**); **Descartar** (no próximo teste a instância volta a ter os arquivos do pack); **Decidir depois** (o cabeçalho mostra "Mudanças do teste para revisar"). Testar de novo com mudanças não revisadas pergunta antes: "Revisar agora", "Descartar e testar", "Cancelar".

| CA | Critério |
|---|---|
| CA-T15-01 | Mudar `dificuldade` numa config do pack faz aparecer só essa chave; aceitar grava só essa linha no arquivo do pack (diff de uma linha). |
| CA-T15-02 | Um config que o Forge apenas reformatou (mesmos valores) não aparece na lista. |
| CA-T15-03 | Nenhum arquivo da lista "sempre ignorados" aparece, mesmo que tenha mudado. |
| CA-T15-04 | Um jar colocado manualmente em `mods/` da instância nunca é copiado para o pack; a ação oferecida é adicionar como referência quando o hash é reconhecido. |
| CA-T15-05 | O conflito de três vias é mostrado quando o arquivo foi alterado no pack (pelo editor) e na instância (no jogo) durante o mesmo teste. |
| CA-T15-06 | Arquivos novos ou alterados na instância em `config/spark/` (`*.sparkprofile`, `*.sparkheap`, `tmp*`), `kubejs/config/web_server.json`, `.probe/`, `.vscode/` e `local/kubejs/` nunca aparecem em "O que mudou durante o teste" (teste com instância sintética). |
| CA-T15-07 | Mudar `renderDistance` no `options.txt` durante o teste não faz aparecer nada em "O que mudou durante o teste", o `options.txt` do pack não muda, e o valor volta igual no teste seguinte (ADR-0067). |

---

### T16 — Salvar versão (P0)

**Onde:** botão **Salvar versão · N alterações** no cabeçalho do pack (T05) e em Histórico (T17). Salvar é sempre **local**: nada vai para o GitHub (para isso, T18).

**Diálogo:**
- **Versão sugerida** com o motivo, editável (validação SemVer; precisa ser maior que a última versão salva):
  - MAIOR: mudou a versão do Minecraft ou o loader; removeu mod que não é "só cliente" (pode apagar blocos/itens de mundos existentes); adicionou ou removeu mod de geração de mundo (categoria `worldgen` no Modrinth);
  - MENOR: adicionou mods, resource packs ou shaders;
  - CORREÇÃO: só atualizações de itens e mudanças de configs.
  - Primeira versão salva: sugere a versão atual do `pack.toml` (`0.1.0` em packs novos).
- **Changelog automático** (pré-visualização): Adicionados, Removidos, Atualizados (`versão antiga → versão nova`), Resource packs e shaders, Configs alteradas (lista de arquivos), Mudança de Minecraft/loader.
- **Notas** (texto livre, opcional) que entram no topo do changelog.
- (1.2) **Incluir as notas dos mods no resumo** (caixa, desmarcada por padrão; o Warden lembra a última escolha do pack): acrescenta a nota de cada item adicionado ou removido (T31).
- **Marcar como versão final** (caixa, desmarcada por padrão): a versão fica pronta para os jogadores e pode ser publicada (T18). Também dá para marcar ou desmarcar depois, no Histórico, enquanto a versão não foi publicada.
- Avisos: "Você removeu mods que podem ter conteúdo nos mundos. Avise quem joga para fazer backup." quando aplicável; isso também entra no changelog numa seção "Atenção".
- Checklist (P1): diagnóstico sem erros; último teste depois da última mudança abriu normalmente; mudanças do teste revisadas.

**Ao salvar:** grava a versão no `pack.toml`, acrescenta a entrada no topo do `CHANGELOG.md`, atualiza o índice, registra no histórico com a versão e o changelog. Sem mudanças desde a última versão: "Nada mudou desde a versão X." e o botão fica desabilitado.

**Depois de salvar:** "Versão X salva" (ou "salva como versão final"), com **Publicar versão X** (só versão final; T18), **Exportar arquivo** (T19) e **Fechar**.

| CA | Critério |
|---|---|
| CA-T16-01 | Adicionar 2 mods e atualizar 1 sugere MENOR e o changelog lista exatamente os 2 adicionados e o atualizado com versões legíveis. |
| CA-T16-02 | Remover um mod "cliente e servidor" sugere MAIOR e inclui a seção "Atenção". |
| CA-T16-03 | Após salvar, o histórico mostra a versão, o `pack.toml` tem a nova versão e `git status` (verificado em teste) está limpo. |
| CA-T16-04 | Tentar salvar `1.0.0` quando a última versão é `1.2.0` é recusado com explicação. |
| CA-T16-05 | Salvar com "Marcar como versão final" deixa a versão como "Versão final · não publicada" no Histórico e oferece "Publicar versão"; nada é enviado ao GitHub (verificado com servidor git local); desmarcar não altera nenhum arquivo do pack. |

---

### T17 — Histórico (P0)

**Onde:** seção **Histórico** do pack (T05), cuja descrição na interface é "Versões salvas e publicação".

**Conteúdo:**
- No topo, **Alterações não salvas**: lista de itens adicionados/removidos/atualizados e arquivos alterados desde a última versão. P1: **Descartar** por arquivo (com confirmação).
- **Publicação para os jogadores** (T18): repositório, visibilidade, última versão publicada, link do pack com **Copiar link** e **Como os jogadores instalam**. Antes da primeira publicação, uma frase explica como os jogadores recebem o pack.
- Linha do tempo das versões salvas: número, data, resumo do changelog e **estado**: "Só salva" (com **Marcar como versão final**), "Versão final · não publicada" (com **Publicar versão** e **Desmarcar**) ou "Publicada" (com a data). Abrir mostra o changelog completo e **Ver diferenças para o estado atual**.
- **Voltar para esta versão:** confirmação explicando que o estado atual fica guardado num ponto de segurança; o pack passa a ficar igual à versão escolhida (arquivos que não existiam nela são removidos); o histórico não é apagado. Depois disso, "Salvar versão" cria uma versão nova a partir dali.
- (1.2) **Desempenho entre versões:** bloco com o resumo de uma linha da última versão com testes comparáveis e o link para a página de detalhe (T33).
- (1.2) Alterações não salvas mostram "Notas e grupos" quando as notas ou os grupos mudaram (T31).
- **Pontos de segurança** (P1): link discreto no fim da seção; lista com data e motivo ("antes de voltar para 1.2.0") e **Recuperar**.

| CA | Critério |
|---|---|
| CA-T17-01 | Voltar para uma versão restaura exatamente a árvore de arquivos dela (comparação de hashes), inclusive removendo arquivos criados depois. |
| CA-T17-02 | Falha no meio da restauração (simulada) deixa o pack no estado anterior completo. |
| CA-T17-03 | Depois de voltar, o estado anterior pode ser recuperado (P0: pelo ponto de segurança registrado no repositório; P1: pela tela). |

---

### T18 — Publicar versão no GitHub (P0)

**Objetivo:** entregar uma versão final aos jogadores. O GitHub do pack distribui o pack: quem joga aponta o packwiz-installer-bootstrap para o **link do pack** e recebe as atualizações ao abrir o jogo (decisão do dono, ADR-0028).

**Onde:** **Publicar versão** em cada versão final do Histórico (T17) e no aviso depois de salvar uma versão final (T16). Só versões finais podem ser publicadas; os jogadores recebem só o que foi publicado.

**O que vai para o GitHub:** só o conteúdo do pack daquela versão: `pack.toml`, `index.toml` e os arquivos do índice (o mesmo conjunto da exportação, T19), mais `CHANGELOG.md` (notas de todas as versões publicadas, a mais nova no topo) e `.gitattributes` com `* -text` (o git nunca muda finais de linha, e os hashes não quebram). Nunca vão: `.warden/`, o histórico de trabalho, versões não publicadas, mundos de teste e registros. Cada publicação vira a ponta da branch `main` do repositório, uma tag `vX.Y.Z` e uma GitHub Release com as notas.

**Antes de publicar** (diálogo "Publicar a versão X para os jogadores"):
- (1.2) **Checagens obrigatórias**, sempre, antes dos avisos: **Segurança dos mods** (T28) para todos os arquivos da versão (os jars que faltam no cache são baixados antes, com progresso) e **Manutenção dos mods** (T29), sem cache. Erro de segurança não resolvido nem confiado e "Arquivo removido" **bloqueiam** a publicação, com as ações de cada um; os demais resultados viram avisos. Enquanto as checagens rodam, o botão final fica desabilitado com "Conferindo os arquivos…".
- **Avisos** (não impedem; com avisos, o botão final é **Publicar mesmo assim**):
  - mods da CurseForge com distribuição bloqueada: "N mods da CurseForge não podem ser baixados automaticamente pelos jogadores." com a lista; quando o mesmo arquivo existe no Modrinth, **Trocar pelo Modrinth** (muda o pack; depois é preciso salvar e publicar uma versão nova);
  - mods **só da CurseForge** (decisão D35, ADR-0051): "N mods só existem na CurseForge e podem deixar de baixar para os jogadores se a CurseForge passar a exigir chave nos downloads." com a lista; para cada um que também existe no Modrinth, **Trocar pelo Modrinth** (o mesmo arquivo quando o Modrinth tem um igual; senão, a versão compatível do mesmo mod, mostrada antes de trocar). Muda o pack; depois é preciso salvar e publicar uma versão nova;
  - versão não testada: "A versão X não foi testada." quando nenhum teste que fechou normalmente usou exatamente o conteúdo da versão, com **Testar agora**;
  - problemas pendentes: "O pack tem N erros." com **Ver problemas**.
- **Bloqueios:** algo com cara de chave ou token no conteúdo a publicar ("Encontramos algo que parece uma chave em config/x.toml, linha N. Remova antes de publicar."); nas Notas para os jogadores, a mesma frase com o nome do campo no lugar do arquivo, ao clicar em **Publicar** e antes de qualquer envio; arquivos que a verificação de higiene reprova (os mesmos de T04 e T19), com **Limpar**. Aqui não há caixas: `saves/` e `screenshots/` ficam no computador da pessoa e só saem do que vai para os jogadores.
- (1.2) A caixa **Incluir as notas dos mods** nas notas da versão, desmarcada por padrão (T31).
- **Notas da versão**, geradas comparando com a **última versão publicada** (não com a última salva): Atenção (remoção de mod que não é só de cliente ou de mod de geração de mundo, como em T16), Adicionados, Removidos, Atualizados (`versão antiga → versão nova`), Resource packs e shaders, Configs alteradas, Mudança de Minecraft/loader; mais "Notas para os jogadores" (opcional). Vão para o `CHANGELOG.md` publicado e para a Release.
- Lista curta do que vai e do que não vai para o GitHub.

**Primeira publicação do pack:** "Primeira publicação deste pack", com o nome do repositório (padrão: nome do pack em minúsculas com hífens) e a visibilidade:
- **Público** (recomendado): "os jogadores recebem atualizações automáticas pelo link do pack. Qualquer pessoa com o link vê os arquivos do pack (mods e configs); nada do seu computador vai junto.";
- **Privado**: "só backup no GitHub. O link não funciona para os jogadores: eles não recebem atualizações automáticas."

Também há **Usar um repositório que já existe** (informar `dono/nome`; o Warden mostra a visibilidade dele). Usa o token do GitHub de Configurações (T21).

**Depois de publicar:** "Versão X publicada", com:
- **Link do pack** (`https://raw.githubusercontent.com/<dono>/<repo>/main/pack.toml`) e **Copiar link**;
- aviso de que o GitHub pode levar alguns minutos para mostrar a versão nova;
- **Como os jogadores instalam (Prism Launcher ou MultiMC)**, com **Copiar instruções**: (1) criar uma instância com a versão do Minecraft e o loader do pack; (2) baixar o `packwiz-installer-bootstrap.jar` e colocar na pasta `.minecraft` da instância; (3) em Editar instância → Configurações → Comandos personalizados, colar no comando antes de iniciar `"$INST_JAVA" -jar packwiz-installer-bootstrap.jar <link do pack>`; (4) abrir o jogo: o pack é baixado agora e atualizado sozinho nas próximas vezes. Linha de ajuda (R5B §11): "Se aparecer um erro 403, o GitHub limitou os downloads por um tempo. Abra o jogo de novo mais tarde ou baixe também o `packwiz-installer.jar` e coloque ao lado do bootstrap.";
- **Instância pronta para o Prism** (P1, decisão D34, ADR-0050): **Baixar instância pronta para o Prism**, o mesmo arquivo anexado à Release, e o texto para o jogador: "Baixe o arquivo e arraste para a janela do Prism Launcher. O Prism baixa os mods sozinho. Ele vai pedir para confirmar os mods que não vêm do Modrinth: pode confirmar. Use 6 GB de memória em Editar instância → Configurações → Memória." e a diferença entre os dois caminhos: "A instância pronta não se atualiza sozinha: a cada versão nova, baixe e arraste o arquivo novo. Para receber as atualizações ao abrir o jogo, use o passo a passo acima." Com mods da CurseForge bloqueados para terceiros, o botão fica desabilitado com o motivo e **Trocar pelo Modrinth**;
- **Copiar texto das notas da versão** e **Abrir a Release no GitHub**.

Com repositório privado, o Histórico mostra "Só backup: o link não funciona para os jogadores" no lugar do passo a passo.

**Erros:** sem internet; token inválido ou expirado ("O GitHub recusou o token. Gere um novo e salve em Configurações."); token sem permissão para criar repositório, enviar ou criar Release (a mensagem diz qual permissão falta); repositório inexistente; o GitHub tem mudanças que não estão aqui (a `main` do repositório não é a última publicação do Warden): bloqueia com explicação e oferece **Substituir o GitHub pelo que está aqui** (dupla confirmação, digitando o nome do pack) ou **Cancelar**; envio feito mas Release não criada: a versão fica "publicada, Release pendente" e **Tentar de novo** cria só a Release. Trazer mudanças do GitHub (pull) é P2.

| CA | Critério |
|---|---|
| CA-T18-01 | Com um token válido e uma conta de teste, publicar a primeira versão final cria um repositório público cuja `main` contém exatamente {`pack.toml`, `index.toml`} ∪ {arquivos do índice} ∪ {`CHANGELOG.md`, `.gitattributes`}, com a tag `vX.Y.Z` e a Release com as notas (teste de integração sob demanda). |
| CA-T18-02 | O token nunca aparece em registros, mensagens de erro, URLs gravadas no `.git/config` ou no frontend (teste de varredura). |
| CA-T18-03 | O packwiz-installer-bootstrap real, apontado para o `pack.toml` publicado (servido por um servidor local que imita o `raw.githubusercontent.com` a partir do repositório remoto de teste), instala o pack numa pasta vazia; depois de publicar a versão seguinte, rodar de novo atualiza a pasta para ela (teste de conformidade). |
| CA-T18-04 | Salvar versões, marcar como final e testar não muda nada no repositório remoto; só "Publicar versão" muda, e a `main` remota nunca contém `.warden/`, commits de trabalho ou versões não publicadas (teste com servidor git local). |
| CA-T18-05 | As notas de uma publicação comparam com a última versão publicada: publicar 1.2.0 depois de 1.0.0, com 1.1.0 salva e não publicada no meio, lista as mudanças de 1.0.0 → 1.2.0, com a seção "Atenção" quando um mod que não é só de cliente foi removido. |
| CA-T18-06 | Antes de publicar: um mod da CurseForge com distribuição bloqueada gera o aviso, com a troca pelo Modrinth quando o mesmo arquivo existe lá; uma versão sem teste que fechou normalmente com o mesmo conteúdo gera "não foi testada"; um config contendo um token no formato `ghp_` bloqueia a publicação apontando arquivo e linha; o mesmo token nas Notas para os jogadores, mesmo partido por marcação do Markdown, impede publicar antes de qualquer envio, apontando o campo e a linha. |
| CA-T18-07 | Os arquivos publicados mantêm os bytes do pack: o hash de cada arquivo lido do remoto confere com o `index.toml`, inclusive para um config com finais de linha CRLF (`.gitattributes` com `* -text`). |
| CA-T18-08 | Uma versão com 2 mods só da CurseForge, um deles com o mesmo arquivo no Modrinth, gera o aviso de mods só da CurseForge com os 2 nomes e **Trocar pelo Modrinth** só no que existe lá; o aviso não bloqueia ("Publicar mesmo assim"); a troca grava a referência do Modrinth e marca a versão para salvar de novo (teste com servidores simulados). |
| CA-T18-09 | (P1) Depois de publicar, **Baixar instância pronta para o Prism** gera o mesmo arquivo que fica anexado à Release (mesmo SHA-256), e o passo a passo cita a memória recomendada do pack (teste com o servidor simulado da API de Releases). |

---

### T19 — Exportar (P0)

**Objetivo:** gerar o pack como arquivo ou pasta, só com o necessário. Para entregar aos jogadores pelo GitHub, o caminho é Publicar versão (T18), que usa o mesmo filtro.

**Onde:** seção **Exportar** do pack (T05): uma página de cima para baixo (antes de exportar → formato → o que vai → destino).

**Formatos:** **Pasta packwiz** (para hospedar em outro lugar) ou **Arquivo .zip do pack packwiz** (P0). Também na v1 (P1, decisão D1): **`.mrpack`** (app do Modrinth e launchers compatíveis) e **.zip da CurseForge** (app da CurseForge), gerados pelo packwiz (`modrinth export` / `curseforge export`) sobre uma cópia limpa do pack e validados depois de gerados; **Pacote para servidor (.zip)** (P1, decisão D22; abaixo) e **Instância pronta para o Prism (.mrpack)** (P1, decisão D34; abaixo).

**Formatos de outros launchers (P1):**
- Antes de gerar, o Warden mostra em linguagem simples o que se perde nesse formato (ex.: a CurseForge não guarda o lado cliente/servidor; o `.mrpack` não guarda descrição de opcionais) — ver R3 §2.3.
- `.mrpack` com mod da CurseForge: se o mesmo arquivo existir no Modrinth (mesmo hash), o Warden oferece trocar a fonte; se não existir e o mod bloquear distribuição por terceiros, a exportação para e explica o motivo; se não bloquear, avisa que o arquivo será embutido e pede confirmação (licença).
- Zip da CurseForge com mod que não é da CurseForge: aviso de que a CurseForge exige aprovação manual de arquivos de fora; pede confirmação.
- `version` do `pack.toml` é obrigatória (o `.mrpack` exige); se faltar, o Warden pede antes de exportar.

**Instância pronta para o Prism (P1; decisão D34; ADR-0050):** um arquivo que o jogador arrasta para o Prism Launcher; o Prism cria a instância e baixa os mods sozinho, os do Modrinth pelo Modrinth e os da CurseForge pela CurseForge, com a chave do próprio Prism. Diferente do `.mrpack` acima, os mods da CurseForge não são embutidos: vão como endereço de download. Antes de gerar, o Warden explica: "O Prism vai pedir para o jogador confirmar os mods que não vêm do Modrinth. Esta instância não se atualiza sozinha: cada versão nova é um arquivo novo." Mod da CurseForge bloqueado para terceiros impede gerar, com **Trocar pelo Modrinth** quando houver; arquivo local de terceiros pede a confirmação de licença. Faltando jars no cache, o Warden baixa antes (para calcular os hashes), com progresso. O mesmo arquivo aparece no resultado do Publicar versão (T18).

**Pacote para servidor (P1; R5B §5.2; ADR-0035):** para quem vai rodar o pack num servidor. Seção "Como os mods chegam ao servidor", com duas escolhas:
- **Baixar os mods pelo link do pack** (padrão, recomendado): o zip leva os scripts `start.bat` e `start.sh`, que rodam o packwiz-installer-bootstrap com `-s server` e `--bootstrap-no-update` (com o installer junto) antes de iniciar o servidor; o servidor se atualiza a cada versão publicada. Exige o pack publicado (T18); sem publicação, a opção aparece desabilitada com o motivo e **Publicar versão**. Os arquivos de `server-overrides/mods/` vão dentro do zip: quando houver algum, o Warden mostra quantos são e pede a mesma confirmação de licença dos mods dentro do zip.
- **Mods dentro do zip**: o Warden baixa os jars e os coloca em `mods/`. Funciona sem internet, mas o zip fica grande; mods da CurseForge bloqueados para terceiros exigem download manual (T20) e o Warden pede confirmação para embutir arquivos de terceiros (licença).

As duas levam só o que o servidor usa: mods cujo lado não é "Só cliente" ("8 mods só de cliente ficam de fora: …"), `config/`, `defaultconfigs/`, `kubejs/` sem `client_scripts/`, `scripts/`, o que estiver em `server-overrides/` e `user_jvm_args.txt` com a memória recomendada; nunca `options.txt` (config pessoal, ADR-0067), `servers.dat`, resource packs nem shaders. Os scripts instalam o loader na primeira execução e pedem o aceite da EULA a quem roda o servidor (o Warden nunca grava `eula=true` no pacote). Aviso "Este pacote ainda não foi testado num servidor" com **Testar como servidor** (T27); com a caixa "Testar no servidor deste computador depois de gerar" (marcada por padrão quando a EULA já foi aceita), o Warden descompacta numa pasta temporária e roda o servidor até "Done": "Pacote para servidor testado: o servidor abriu em 34 s."

**Antes de exportar (sempre):**
1. Verificação de higiene (a mesma de T04).
2. Diagnóstico: com erros, aviso "O pack tem N erros." com **Ver** e **Exportar mesmo assim**.
3. Alterações não salvas: "A exportação vai usar o estado atual, que não é uma versão salva. Recomendamos salvar uma versão antes." com **Salvar versão** e **Continuar**. P1: exportar uma versão salva específica.

**Pré-visualização:** árvore com exatamente o que vai, contagem e tamanho por pasta, e:
- mods/resource packs/shaders por referência (quantos; não incluem o arquivo);
- arquivos locais incluídos (marcados, com tamanho);
- configs incluídos;
- alertas: arquivos grandes (> 20 MB), padrões suspeitos de cache, arquivos soltos na raiz do pack.
- Excluir algo da exportação = **Excluir do pack** (adiciona regra ao `.packwizignore`, mostrando a mudança).

**Resultado:** contém só `pack.toml`, `index.toml` e os arquivos listados no índice. Nunca `.warden/`, `.git/`, `CHANGELOG.md` nem nada fora do índice. Mensagem final com **Abrir pasta**.

| CA | Critério |
|---|---|
| CA-T19-01 | O conjunto de arquivos exportados é exatamente {`pack.toml`, `index.toml`} ∪ {arquivos do índice} (teste comparando listas). |
| CA-T19-02 | Rodar `packwiz refresh` na pasta exportada não produz diferença; o packwiz-installer real instala a partir dela numa pasta vazia sem erro (teste de conformidade). |
| CA-T19-03 | Um `crash-reports/x.txt` criado à mão na pasta do pack aparece como alerta de higiene e não é exportado depois de "Limpar". |
| CA-T19-04 | (P1) O `.mrpack` gerado abre como zip válido, contém `modrinth.index.json` válido pelo esquema do formato (nenhum `env` com valor fora da especificação, como `unknown`), `overrides/` só com arquivos do índice, e é importável pelo Modrinth App ou por um launcher compatível (teste de integração + verificação manual no marco). |
| CA-T19-05 | (P1) O zip da CurseForge gerado contém `manifest.json` válido, `overrides/` só com arquivos do índice, e nenhum jar de mod de terceiros sem confirmação explícita (teste com pack contendo mod da CurseForge, do Modrinth e local). |
| CA-T19-06 | (P1) O pacote para servidor pelo link contém `start.bat`, `start.sh`, `user_jvm_args.txt`, o bootstrap e o installer fixados, configs e `kubejs/` sem `client_scripts/`, e nenhum mod "Só cliente", `options.txt`, resource pack ou shader; descompactado numa pasta vazia com o pack publicado num servidor local que imita o GitHub, `start.sh` instala os mods do lado servidor e o servidor chega a "Done" depois de aceitar a EULA (teste de conformidade em Linux; roteiro manual com `start.bat` no Windows). |
| CA-T19-07 | (P1) O pacote com mods dentro do zip contém os jars dos mods de servidor com o hash do índice; um mod da CurseForge bloqueado abre o download manual (T20) antes de gerar; nenhum arquivo de terceiros entra sem a confirmação de licença, também no pacote pelo link (os mods de `server-overrides/mods/`). |
| CA-T19-08 | (P1) Com "Testar no servidor deste computador depois de gerar", um pacote com um mod de cliente marcado como "Cliente e servidor" falha na validação com o trecho do log do servidor e o mod apontado; um pacote correto termina com "Pacote para servidor testado" e o tempo até "Done". |
| CA-T19-09 | (P1) A instância pronta para o Prism de um pack com mods do Modrinth, da CurseForge, de link direto e local tem `modrinth.index.json` válido pelo esquema, com cada mod do Modrinth em `cdn.modrinth.com`, cada mod da CurseForge em `edge.forgecdn.net` (nenhum jar da CurseForge em `overrides/`), `sha1`, `sha512` e `fileSize` iguais aos do arquivo real, Minecraft e loader com a versão exata do `pack.toml` e `overrides/` só com arquivos do índice; um mod da CurseForge bloqueado para terceiros impede gerar, com a troca pelo Modrinth quando existe (teste com servidores simulados). |
| CA-T19-10 | (P1) Arrastar a instância pronta para o Prism Launcher 11.x no Windows cria a instância, baixa todos os mods depois de confirmar os de fora do Modrinth e o jogo entra no mundo (roteiro manual no marco M4, com captura de tela). |

---

### T20 — Downloads manuais da CurseForge (P0)

**Quando aparece:** ao adicionar (aviso antecipado) e na etapa "Copiar o pack para o teste" (T13), para mods cujo autor bloqueou downloads por apps de terceiros. Os mesmos mods geram um aviso antes de publicar (T18).

**Conteúdo:** lista com nome, arquivo esperado e estado (aguardando, encontrado, hash não confere). Para cada um: **Abrir página de download** (navegador) e **Selecionar arquivo baixado…**. P1: o Warden observa a pasta Downloads e reconhece os arquivos pelo hash automaticamente.

**Regras:** o arquivo vai para o cache do Warden, nunca para a pasta do pack. Hash diferente do esperado: recusa ("Este não é o arquivo certo."). Quando todos forem encontrados, o teste continua sozinho. Aviso: "Quem jogar o pack também vai precisar baixar esses mods manualmente."

| CA | Critério |
|---|---|
| CA-T20-01 | Selecionar um arquivo com hash errado é recusado; com o hash certo, o mod é instalado na instância e o teste prossegue. |
| CA-T20-02 | Após o fluxo, a pasta do pack não contém o jar. |

---

### T21 — Configurações do app (P0)

Menu lateral com uma página para cada assunto, nesta ordem, cada uma com o seu endereço (`/configuracoes/<página>`; esboço aprovado `design/bug-01/configuracoes.html`, versão 2 · menu lateral; ADR-0070). O menu marca a página atual e mostra um dado curto onde o esboço mostra: em Chaves e contas, o número de chaves recusadas no último teste; em Sensor Sculk, o provedor das conversas novas; em Armazenamento, o espaço usado; em Sobre, a versão. No rodapé do menu: "Chaves no Cofre do Windows". A página usa a largura toda da janela. Abre pelo topo de Meus packs (na Geral) ou por links de contexto (ex.: "Abrir Configurações" quando falta uma chave) e volta para Meus packs.

| Página | Conteúdo |
|---|---|
| Geral | Pasta padrão dos packs; nome do jogador do teste; "Rever boas-vindas". |
| Chaves e contas | As 5 chaves com o mesmo formato de linha (serviço, para que serve, situação, final da chave `••••xxxx`), em dois grupos: **Mods e publicação** (CurseForge, GitHub) e **Sensor Sculk, na ordem de preferência** (Claude, Gemini, OpenAI, na ordem escolhida em Sensor Sculk). À direita, o detalhe da chave escolhida: situação (**Funcionando** com a hora do último teste, **Recusada** com a frase do serviço, **Testando…**, **Não testada** ou **Sem chave**), final da chave, nas de IA a posição no Sculk e os modelos, **Testar** / **Substituir** / **Remover** e o passo a passo "Como criar", com o link; o do GitHub indica as permissões necessárias para publicar (T18). Sem chave, o campo de senha com **Salvar**; salvar testa a chave na hora. A chave inteira nunca aparece de novo. **Testar todas** no alto. As chaves ficam sempre no cofre do sistema (ADR-0069). |
| ✦ Sensor Sculk | **Preferência de provedor:** a ordem dos três provedores (arrastar, setas ou Alt+↑/↓). A conversa nova usa o **1º da ordem com a chave funcionando**; os outros com chave são **Reserva**; sem chave, **Pulado: sem chave**; com a chave recusada no último teste, **Pulado: chave recusada**, com aviso e **Substituir a chave**. Ao lado, só para consulta, o modelo de cada modo (Claude: Procurar rápido = Sonnet, Procurar a fundo = Opus; OpenAI pelos modelos da conta; Gemini sem escolha: o Flash, com a troca sozinha para o Flash-Lite no limite diário), sem quebrar nome de modelo. Prévia do campo de pergunta mostrando onde o seletor de modo aparece. Uma conversa já começada continua no provedor dela (ADR-0060 e ADR-0070). |
| Teste | Memória padrão (Automático/fixo); **Java**: tabela com cada Java instalado pelo Warden, os packs que o usam e por que aquela versão (o mais novo que funciona; ADR-0029), com **Procurar atualizações do Java** e **Remover Javas sem uso**; mostrar versões beta/alpha dos mods; verificação automática de atualizações (intervalo); P1: **EULA do Minecraft** ("Aceita em 01/10/2026" com **Revogar**, ou "Ainda não aceita"; usada pelo servidor local, T27, decisão D19). |
| Editor de configs | Mostrar diferenças antes de salvar (ligado). |
| Privacidade e registros | Nível de detalhe dos registros (normal/detalhado); abrir pasta de registros. |
| Armazenamento (P1) | Espaço usado por cache, arquivos do Minecraft, Javas e instâncias, com uma barra por item e o total; **Limpar cache**. |
| Sobre o Warden | T23, sempre a última. |

**Regras:** chaves e tokens ficam sempre no cofre do sistema (Gerenciador de Credenciais do Windows; Secret Service no Linux); nunca no `settings.json`, nos packs, nos registros ou no GitHub. Quem usava o antigo modo `.env` tem as chaves levadas para o cofre ao abrir o app, e o `.env` só é apagado depois de o cofre gravar e conferir cada chave (ADR-0069, que substitui a ADR-0025). O resultado do último teste de cada chave (funcionando ou recusada, com a hora) fica em `key-checks.json`, sem nada da chave.

| CA | Critério |
|---|---|
| CA-T21-01 | Salvar uma chave e reiniciar o app mantém a chave guardada, mostrada só como `••••` e os 4 últimos caracteres; o `settings.json` não contém a chave (teste de varredura). |
| CA-T21-02 | "Testar" da CurseForge com chave inválida mostra "A CurseForge recusou a chave." e a chave fica **Recusada** até ser testada de novo ou substituída. |
| CA-T21-03 | (saiu com a ADR-0069: não há mais modo `.env` para trocar.) |
| CA-T21-04 | A tabela de Java aparece em Teste e lista cada Java instalado com os packs que o usam e o motivo; para um pack Forge 1.7.10, o motivo diz que o Forge dessa versão só abre no Java 8; com uma atualização nova do Java 17 publicada (servidor simulado), "Procurar atualizações do Java" a instala, e a antiga é removida quando nenhum jogo a usa. |
| CA-T21-05 | (P1) Aceitar a EULA na primeira vez que um servidor local vai abrir grava o aceite com a data em `settings.json`; Configurações mostra a data e **Revogar**; depois de revogar, o próximo servidor local pede o aceite de novo e nenhum `eula.txt` com `eula=true` é gravado antes disso. |
| CA-T21-06 | (P1) Em Sensor Sculk, mudar a ordem dos provedores (setas, arrastar ou Alt+↑/↓) grava a ordem; a conversa nova usa o 1º com a chave funcionando; um provedor sem chave ou com a chave recusada é pulado, com o motivo na linha; reiniciar mantém a ordem; remover a chave do provedor em uso avisa quem assume; nenhuma chave aparece em `settings.json` nem em `ai/settings.json` (teste de varredura). |
| CA-T21-07 | (P1) Um `ai/settings.json` antigo, só com `aiProvider` (ou sem ele, como Gemini), abre com esse provedor em primeiro na ordem e os outros na ordem da tela. Quem estava no antigo modo `.env` tem as chaves (as cinco) levadas para o cofre ao abrir o app, com aviso, e o `.env` some; uma falha simulada no meio não perde nenhuma chave e deixa o `.env` onde estava (teste de varredura). |

---

### T22 — Tarefas em andamento (P0)

Painel (gaveta) aberto pelo indicador do rodapé, presente em todas as telas do app e do pack (não é item de menu): operações em andamento com progresso e **Cancelar** (quando a operação permite), e as últimas 50 concluídas com resultado. Toda operação que leva mais de 300 ms mostra progresso; toda operação que pode levar mais de 2 s e não altera o pack de forma irreversível pode ser cancelada. Erros têm **Ver detalhes**.

| CA | Critério |
|---|---|
| CA-T22-01 | Cancelar a sincronização do pack (download de mods para a instância) no meio para em até 2 s e não deixa arquivo incompleto com nome final (só `.part` no cache, limpos depois). O mesmo vale para a preparação do Minecraft, conforme os critérios do motor (ARCHITECTURE §7.1). |

---

### T23 — Sobre (P0)

Última página de Configurações ("Sobre o Warden", T21), não uma tela à parte. Conteúdo: versão e commit do Warden, commit do packwiz embutido, aviso legal da Mojang/Microsoft (T01), créditos e licenças de terceiros (gerados automaticamente), link de apoio ao Forge (pedido do próprio instalador do Forge; R2 §3.4).

---

### T24 — Importar modpack (P1)

**Objetivo:** trazer para o Warden um modpack feito em outro app (decisão D15; ADR-0035; R5B §5.1).

**Onde:** **Abrir ou importar…** em Meus packs (T04). O Warden reconhece o tipo pelo conteúdo: `.mrpack` (`modrinth.index.json`), zip da CurseForge (`manifest.json`), pasta ou zip de instância do Prism Launcher ou MultiMC (`instance.cfg` e `mmc-pack.json`), pasta de instância do app da CurseForge (`minecraftinstance.json`).

**Página Importar modpack** (nível do app, com "← Meus packs"):
- **O que foi reconhecido:** tipo do arquivo, nome, versão, Minecraft e loader; **licença do projeto** quando vier na fonte, com aviso se não for livre ("All Rights Reserved: as configs e os arquivos são trabalho do autor. Para uso pessoal, tudo bem; para redistribuir, peça permissão.").
- **Nome e pasta** do pack novo (mesmas regras do T03, etapa 1).
- **Resumo da conversão** (lista, com contagens e "Ver lista"): **viram referência** (Modrinth ou CurseForge, inclusive jars soltos identificados pelo hash); **ficam como arquivo local** (jars que não estão em nenhuma loja, com aviso de licença); **para revisar** (lado desconhecido, `env` fora da especificação, `client-overrides/`, opcionais sem padrão definido); **não entram** (lixo encontrado pela verificação de higiene do T04, como `.mixin.out/`, `xmcl.json`, `mods/.connector/temp/`, logs e caches). `server-overrides/` vai para a pasta `server-overrides/` do pack, que só o pacote para servidor usa.
- (1.2) **Segurança dos arquivos:** os jars que ficam como arquivo local passam pela checagem de segurança (T28) antes de o pack ser criado, com atenção redobrada (os pontos de atenção valem para eles); com erro de segurança, o resumo mostra o arquivo em "não entram", com **Confiar neste arquivo…** como saída.
- **Instância do Prism:** a memória e os argumentos da instância viram um **perfil do teste** (T11); `options.txt` e `servers.dat` são perguntados ("Levar suas preferências para o pack?"); um `options.txt` que for para o pack dispara o aviso de migração das configs pessoais na abertura seguinte (T12, ADR-0067).
- **Importar como pack novo**: cria o pack (repositório git, arquivos de controle, `.warden/`) e abre em Mods com o aviso "N itens para revisar" em Problemas. O arquivo de origem nunca é alterado.

**Estados:** lendo o arquivo (progresso); loader não suportado (Quilt: mesma mensagem do T04, nada é criado); zip da CurseForge sem chave da CurseForge: "Para importar um modpack da CurseForge, o Warden precisa da sua chave da CurseForge." com **Abrir Configurações**; arquivo corrompido ou com caminhos perigosos: recusa com o motivo, nada é criado.

| CA | Critério |
|---|---|
| CA-T24-01 | Importar um `.mrpack` real (corpus com o "Create+", que traz `.mixin.out/`, `xmcl.json`, `mods/.connector/temp/` e `env: "unknown"`) cria um pack em que cada arquivo do `cdn.modrinth.com` vira `.pw.toml` com `[update.modrinth]`, o lixo não entra, os itens com `env` desconhecido ficam "Cliente e servidor" com o aviso de lado desconhecido, e o `packwiz refresh` seguinte não produz diferença (teste de integração com o packwiz real e servidor simulado). |
| CA-T24-02 | Um `.mrpack` com `files[].path` contendo `..`, caminho absoluto ou letra de drive é recusado sem criar nada (teste de segurança). |
| CA-T24-03 | Importar um zip da CurseForge usa o `packwiz curseforge import` em staging e corrige o lado pelo Modrinth quando o mesmo arquivo (SHA-1) existe lá; sem chave da CurseForge, mostra a mensagem e não faz nenhuma requisição (servidores simulados). |
| CA-T24-04 | Importar uma instância do Prism com `mods/.index/*.pw.toml` reaproveita esses metadados (sem os campos `x-prismlauncher-*`), identifica por hash os jars sem metadados e cria o perfil do teste com a memória do `instance.cfg`; mundos, logs e caches da instância não entram. |

---

### T25 — Busca do culpado (P1)

**Objetivo:** achar sozinho o mod, ou a combinação de mods, que causa um problema que se repete, quando as regras e o log não bastam (decisão D15 e D23; ADR-0031; R5A §3).

**Onde:** é um **modo da tela do teste** (não é seção). Começa por **Encontrar o mod culpado** no resultado "O jogo travou", em Problemas → Travamentos, no menu ▾ do Testar ("Encontrar o mod culpado…") ou por proposta da IA. Durante a busca, o botão do cabeçalho mostra "Buscando o culpado: ver progresso", e as 5 etapas do teste dão lugar à **trilha de rodadas**.

**Configuração** (diálogo "Encontrar o mod culpado"):
- **O que acontece:** Trava ao abrir o jogo (padrão quando vem de um travamento no carregamento) · Trava ao entrar no mundo · Aparece uma mensagem no log (escolher a linha no console) · Outra coisa: eu digo se aconteceu (**modo assistido**).
- **Como funciona**, em linguagem simples: "O Warden abre o jogo várias vezes com partes do pack, numa cópia separada. Seu pack, a instância de teste e seus mundos não mudam. As bibliotecas exigidas sempre vão junto com quem precisa delas. Não mexa na janela do jogo durante a busca: o Warden entra no mundo e fecha o jogo sozinho." Lista do que fica sempre ligado (o loader e bibliotecas que todos exigem) e do que fica desligado durante a busca (spark e Crash Assistant).
- **Estimativa:** "11 a 19 rodadas · cerca de 17 a 29 minutos neste pack. Dá para pausar e cancelar a qualquer momento." (decisão D23). Calculada pelo Warden com o tempo que o pack leva para entrar no mundo (**medido na rodada 0** e atualizado a cada rodada) e com o número de mods: um culpado sozinho leva ⌈log₂ n⌉ + 4 rodadas; uma dupla, ⌈log₂ n⌉ + ⌈log₂ p⌉ + 5 (p = posição do segundo mod na ordem da busca, no máximo n); cada rodada custa quase o mesmo que abrir o pack inteiro mais 20 s, mesmo com metade dos mods (spike S-R5-3 §8). Antes da rodada 0, a faixa usa o último teste do pack. Num pack de 300 mods que demora 2 min 30 s para entrar no mundo, uma dupla pode levar cerca de 1 hora; o diálogo mostra esse número sem arredondar para baixo.
- Quando a entrada no mundo exige servidor (Minecraft anterior a 1.20, ou problema de servidor): aviso explicando por que o Warden precisa abrir um servidor local, com a memória necessária e o pedido da EULA se ainda não foi aceita (decisão D18). Sem o aceite, a busca usa o modo assistido.
- **Começar a busca** / **Cancelar**.

**Durante a busca:** título "Buscando o mod culpado"; linha "Rodada 6 de 11 a 19 · 7 mods ainda suspeitos · 9 min até agora"; trilha de rodadas (cada rodada com o resultado em ícone e palavra: Passou, Travou igual, Travou diferente (não conta), Tempo esgotado, Em andamento, Ainda não); painel **O que o Warden está fazendo agora** ("Rodada 6: abrindo o jogo com 69 dos 118 mods. Se travar igual, o culpado está entre os 3 mods acrescentados agora."); lista recolhível dos mods ainda suspeitos; tabela das rodadas (rodada, mods ligados, resultado, tempo, **Ver log**). Ações: **Pausar depois desta rodada** (o estado fica guardado e a busca continua depois, até em outro dia) e **Cancelar busca** (confirmação; encerra o jogo, apaga a cópia e guarda o resultado parcial: "O culpado está entre estes 7 mods").
- **Modo assistido:** cada rodada abre o jogo e pergunta "Faça o que causa o problema e diga o que aconteceu": **Aconteceu** · **Não aconteceu** · **Não deu para testar**. Se o jogo travar sozinho, a rodada é marcada sem perguntar.
- **Não reproduziu:** se o problema não aparecer em 3 testes seguidos na rodada 0: "O problema não apareceu em 3 testes seguidos. A busca só funciona com problemas que se repetem." Problema que aparece em menos de ~30% das vezes: o Warden recomenda não fazer a busca e mostra o tempo extra se você quiser mesmo assim.
- **Sem mods já trava:** "Mesmo sem mods o jogo trava. A causa está no Java, no driver de vídeo ou nos ajustes do teste." com link para Ajustes do teste.
- **Resultados que se contradizem:** a busca para e explica ("Os testes se contradizem: o mod X parece evitar o problema. Isso acontece com mods de compatibilidade."), com a tabela das rodadas.

**Resultado:** "Culpado encontrado: Epic Fight (junto com o Supplementaries)", a explicação ("Sem o Epic Fight, entrou no mundo normalmente; só com o Epic Fight e o Supplementaries, travou com a mesma mensagem."), a confiança ("alta: confirmado em 2 testes de controle"), rodadas e tempo, e as ações **Remover Epic Fight do pack** (confirmação normal), **Ver o que o Epic Fight altera no jogo** (raio-x já filtrado nos dois mods), **✦ Perguntar à IA** e **Ver as rodadas**. Quando a confirmação final mostra outro culpado independente: "Há outro problema além deste." com **Continuar a busca sem o Epic Fight**. O resultado fica ligado ao travamento em Problemas → Travamentos.

| CA | Critério |
|---|---|
| CA-T25-01 | Com um jogo simulado que trava sempre que os mods X e Y estão juntos, num pack sintético de 118 mods com cadeias de dependência, a busca encontra {X, Y} em no máximo ⌈log₂ 118⌉ + ⌈log₂ p⌉ + 5 rodadas (p = posição de Y na ordem; 19 no pior caso), nunca liga um mod sem as dependências obrigatórias dele e confirma o resultado com os 2 testes de controle (teste de domínio do algoritmo com o executor simulado). |
| CA-T25-02 | Uma rodada que termina com outra assinatura ("travou diferente") não conta como reprodução; um `NoClassDefFoundError` de uma classe de um mod que não estava ligado vira dependência inferida, com o aviso "o mod X usa Y sem declarar a dependência", e a rodada é refeita (teste de domínio). |
| CA-T25-03 | Cancelar no meio encerra o jogo em até 5 s, apaga a instância da busca, guarda o resultado parcial e não altera o pack, a instância de teste nem os mundos (hash antes e depois); pausar e reabrir o app continua da rodada seguinte, a partir do `state/bisect.json` (teste de integração). |
| CA-T25-04 | No modo assistido, cada rodada mostra as três respostas, e um travamento detectado sozinho marca a rodada sem perguntar (teste de componente). |
| CA-T25-05 | Para cada faixa da matriz L-05, os marcadores de sucesso e de falha usados pela busca são os documentados no spike S-R5-3, com golden tests de logs reais; em Forge 1.12.2, a busca usa `-Dfml.queryResult=confirm` para não parar na tela de mods ausentes do mundo; em Fabric, `-Dfabric.noGui`. |
| CA-T25-06 | (com T27) Num pack Forge 1.16.5 com o problema "trava ao entrar no mundo", a busca explica que precisa do servidor local e pede antes de abrir; com o aceite, cada rodada sobe o servidor em `127.0.0.1` com uma cópia descartável do mundo e fecha o servidor ao fim da rodada. |
| CA-T25-07 | Com os golden logs reais do spike S-R5-3: a tela de erro de carregamento do NeoForge e do Forge (`neo-dep-faltando.log`, `forge-dep-faltando.log`) dá "Travou", nunca "Passou", mesmo com os marcadores de menu no log; `Couldn't place player in world` dá "Travou" sem crash report e o Warden encerra o jogo; um jogo NeoForge que fica aberto sem log novo depois de `Starting integrated minecraft server` por mais que o limite é encerrado e a rodada vira "Travou"; Java errado vira problema de ambiente, não de mod (teste de domínio do veredito). |
| CA-T25-08 | A instância de cada rodada tem `onboardAccessibility:false` no `options.txt` (1.21+), `showLoadWarnings = false` no `config/forge-client.toml` (Forge 1.20.1), `-Dfabric.noGui=true` (Fabric e Quilt) e o mundo de teste copiado antes de abrir; numa dependência sem `type` no `neoforge.mods.toml`, o mod dependido fica sempre ligado com quem precisa dele, e num pack com Sinytra Connector as dependências do `fabric.mod.json` entram no grafo (teste de integração da materialização do subconjunto e do grafo). |

---

### T26 — Editor de scripts KubeJS e CraftTweaker (P1)

**Objetivo:** editar os scripts do pack com ajuda, ver os erros que o jogo encontrou e recarregar sem fechar o jogo (decisão D15; ADR-0037; R5B §3).

**Onde:** em **Configs** (T12): arquivos `.js` de `kubejs/` e `.zs` de `scripts/` abrem no mesmo editor, com os recursos abaixo. Durante o teste, **Recarregar scripts** fica na tela do teste (T13).

**Conteúdo:**
- Barra do editor com a versão detectada ("KubeJS 6 · Forge 1.20.1", "CraftTweaker 14 · Forge 1.20.1"); pack sem KubeJS nem CraftTweaker: os arquivos abrem como texto comum.
- **Realce** de JavaScript e de ZenScript.
- **Trechos prontos ▾** dos eventos mais usados, por versão (KubeJS: receitas, tags, registro de itens, dicas de item; CraftTweaker: receitas de bancada e afins).
- **Autocompletar de IDs** de itens, blocos e tags (`minecraft:stone`, `#forge:ingots/iron`) lidos dos jars do pack, sem abrir o jogo; com o jogo aberto e o KubeJS 7, também os do servidor web local do KubeJS.
- **Erros dos scripts:** painel com os erros e avisos do último teste (logs `logs/kubejs/*.log` e `crafttweaker.log`; com o jogo aberto e o KubeJS 7, ao vivo), cada um com arquivo e linha clicáveis e a linha original do log.
- **Recarregar no jogo:** com KubeJS 7 e o jogo aberto, pelo servidor web local do KubeJS (o Warden lê o token na instância de teste); com o servidor local aberto (T27), pelo console do servidor; nos outros casos, o Warden mostra o comando certo para a versão ("/kubejs reload server_scripts", "/reload") com **Copiar**. Sem jogo aberto, o botão fica desabilitado com o motivo. Com o jogo aberto, salvar grava na instância de teste e oferece **Salvar e recarregar**; o script volta ao pack por "O que mudou durante o teste".
- **Abrir no VS Code** abre a pasta da instância de teste no VS Code (quando instalado).
- Fora da v1 (P2): autocompletar completo com tipagens do ProbeJS e servidor de linguagem.

| CA | Critério |
|---|---|
| CA-T26-01 | Num pack Forge 1.20.1 com KubeJS 6, `kubejs/server_scripts/receitas.js` abre com realce, a barra mostra "KubeJS 6 · Forge 1.20.1" e "Trechos prontos" oferece os eventos dessa versão; digitar `'minecraft:copper_` lista `minecraft:copper_ingot` a partir dos jars do pack (teste de componente + domínio com jars de teste). |
| CA-T26-02 | Depois de um teste em que o KubeJS registrou `receitas.js#16: … Invalid item: minecraft:copper_ingott`, o painel Erros dos scripts mostra o erro na linha 16 e clicar leva à linha (golden test com log real). |
| CA-T26-03 | Com KubeJS 7 e o jogo simulado expondo o servidor web local em `127.0.0.1`, **Recarregar no jogo** chama `POST /api/reload/server` com o token lido da instância de teste; o token nunca aparece na interface, nos registros nem no pack (teste com servidor simulado e varredura). |
| CA-T26-04 | Com KubeJS 6 e só o cliente aberto, **Recarregar no jogo** mostra o comando `/kubejs reload server_scripts` com **Copiar**; com o servidor local aberto, envia o comando pelo console do servidor e mostra a resposta. |

---

### T27 — Testar como servidor (servidor local, P1)

**Objetivo:** abrir o pack como servidor neste computador, só quando você pede, para conferir que ele funciona no servidor (decisões D18 e D19; ADR-0032; R5B §4.2).

**Onde:** menu ▾ do Testar → **Testar como servidor…**. O servidor local também é usado, sempre perguntando antes, para validar o pacote para servidor (T19) e pela busca do culpado (T25). Nunca faz parte do ▶ Testar normal.

**Fluxo:**
1. **EULA (só na primeira vez):** diálogo "Aceitar a EULA do Minecraft?" com o link https://aka.ms/MinecraftEULA e o texto "Para abrir um servidor do Minecraft, a Mojang exige que você aceite a EULA. O Warden pergunta só uma vez e lembra a sua resposta; dá para revogar em Configurações." Botões **Aceito a EULA** e **Agora não**.
2. **Opções:** **Abrir o servidor e entrar nele com o jogo** (recomendado: testa os dois lados) ou **Só o servidor** (mais leve). Memória do servidor e do jogo, a soma e a RAM livre agora ("Servidor 4 GB + jogo 6 GB = 10 GB · livre agora: 13 GB"); se não couber, aviso com a sugestão de "Só o servidor" ou de diminuir a memória. Texto fixo: "Só aceita conexões deste computador (127.0.0.1) e fecha sozinho quando o teste acabar." Lista dos mods que ficam de fora por serem só de cliente. **Abrir servidor e testar**.
3. **Tela do teste com servidor:** a etapa "Preparar o servidor" (instalar o servidor do loader na primeira vez, copiar o pack só com os mods de servidor) entra antes de "Abrir o jogo". Com os dois abertos, o console tem "Mostrando: Servidor · Jogo" (caixa de seleção, não aba) e o console do servidor tem uma linha de comando ("Enviar comando ao servidor"). O jogo entra direto no servidor. **Parar jogo e servidor** encerra os dois (o servidor recebe `stop` e, se não fechar em 60 s, é encerrado à força).
4. **Resultado:** o que aconteceu em cada lado ("O servidor abriu em 14 s e fechou normalmente; o jogo entrou no servidor"), com "Por que travou" para o lado que travou (por exemplo, "O mod X é de cliente e derrubou o servidor", com o trecho do log do servidor).

| CA | Critério |
|---|---|
| CA-T27-01 | Para Fabric 1.21.1, NeoForge 1.21.1, Forge 1.20.1 e Forge 1.12.2, o servidor local instala, chega a `Done (…)! For help, type "help"` e fecha com `stop` em até 60 s; o `server.properties` tem `server-ip=127.0.0.1`, `online-mode=false`, `enable-rcon=false` e uma porta livre (teste de integração sob demanda + matriz). |
| CA-T27-02 | Sem a EULA aceita, nenhum `eula.txt` com `eula=true` é gravado e o servidor não é iniciado; depois do aceite, a pergunta não aparece de novo (teste de integração). |
| CA-T27-03 | Com RAM livre menor que servidor + jogo (valor simulado), o diálogo mostra o aviso antes de abrir e sugere "Só o servidor"; nada é iniciado sem confirmação. |
| CA-T27-04 | Um pack com um mod só de cliente marcado como "Cliente e servidor" que derruba o servidor termina com o resultado "o servidor travou", o mod apontado e o trecho do log do servidor; mods com lado "Só cliente" não são copiados para a pasta do servidor. |
| CA-T27-05 | Fechar o Warden com o servidor aberto, depois de confirmar, não deixa processo `java` do servidor órfão; ao fim do teste, a porta é liberada (teste de integração). |

---

### Warden 1.2 "Profissional": telas T28 a T33

As telas T28 a T33 são da **versão 1.2** do app (decisão D33; §4), construída depois da v1. Mudanças da 1.2 em telas da v1 aparecem nelas com a etiqueta "(1.2)". Onde cada função mora e por quê: `docs/design/ESTRUTURA.md` §14 (ADR-0045). Até 25/10/2026 esta versão se chamava 1.1; a 1.1 passou a ser o lote do relatório de bugs nº 1 (ADR-0071). Nas ADR-0039 a ADR-0047 e nos registros antigos, "1.1" ainda quer dizer esta versão.

---

### T28 — Segurança dos mods (1.2)

**Objetivo:** saber se algum arquivo de mod do pack foi adulterado ou tem um sinal conhecido de programa malicioso, antes de abrir o jogo e antes de entregar o pack aos jogadores (decisão D27; ADR-0040 e ADR-0041). Em 2023, o caso "fractureiser" pôs código malicioso em mods publicados na CurseForge por contas roubadas; em 2024, o "Windows Borderless" fez o mesmo no Modrinth; e de 2025 em diante apareceram vários mods falsos fora das plataformas, que roubam a sessão do Minecraft, do Discord e do navegador (pesquisa em ADR-0040).

**Onde:** página de detalhe **Segurança dos mods** dentro de Problemas (T14), com "← Problemas", aberta pela linha "Segurança dos mods" do painel **Verificações do pack** e pela linha "Segurança" da saúde do pack. Também: bloco **Segurança do arquivo** nos detalhes do item (T07); etapa "Verificação final" do teste (T13); **Checagens obrigatórias** do Publicar versão (T18); adicionar por arquivo ou link direto (T08); importar (T24).

**O que o Warden faz, em duas partes** (nada é executado; os arquivos só são lidos):
1. **Conferência com o arquivo oficial.** Para cada arquivo de mod, o Warden calcula o hash (a "impressão digital" do arquivo) e pergunta ao Modrinth e à CurseForge se aquele arquivo é o que eles distribuem. Só o hash sai do computador, nunca o arquivo. Itens do Modrinth: o SHA-512 tem de existir no Modrinth e pertencer ao projeto e à versão que o `.pw.toml` diz. Itens da CurseForge: o arquivo é achado pela impressão digital da CurseForge e confirmado pelo SHA-1 que a API informa; arquivo marcado pela CurseForge como "malware detectado" vira erro. Arquivo do computador e link direto: procurados pelo hash nas duas plataformas. O endereço de download dos `.pw.toml` também é conferido: um item "do Modrinth" que baixa de outro site, ou cujo hash não é o do arquivo oficial daquela versão, não confere.
2. **Busca de sinais conhecidos.** O Warden abre cada classe dos jars (inclusive dos jars embutidos dentro de outros) e procura, numa lista que vem junto com o Warden, os **sinais de programa malicioso conhecido** (por exemplo, o código injetado pelo fractureiser e os hashes dos arquivos maliciosos já identificados). Nos arquivos que **não** conferem com nenhum arquivo oficial (arquivos do computador, links diretos, jars vindos de packs importados), procura também **pontos de atenção**: carregar código de um endereço da internet, montar textos escondidos em bytes, executar programas do sistema, endereços de webhooks do Discord e de sites de colagem, IPs fixos, caminhos de dados de navegador e de contas de launcher. Pontos de atenção não são aplicados a arquivos oficiais, porque mods legítimos usam essas coisas (o Sodium executa um programa do sistema para descobrir a placa de vídeo, por exemplo) e o aviso viraria ruído.

**Resultados por arquivo** (sempre com ícone e palavra):

| Resultado | Quando | Gravidade em Problemas |
|---|---|---|
| **Confere com o arquivo oficial do Modrinth** / **da CurseForge** | Hash confirmado na plataforma, para o projeto e a versão certos | — |
| **Arquivo do computador: nenhum sinal conhecido** | Fora das plataformas, sem sinal e sem ponto de atenção | Informação ("3 arquivos não estão em nenhuma plataforma") |
| **Pontos de atenção** | Fora das plataformas e com um ou mais pontos de atenção | Aviso, com a lista do que foi visto e onde (classe e trecho) |
| **Não confere com o arquivo oficial** | O arquivo diz ser um mod e uma versão que existem na plataforma (pelo `.pw.toml` ou pelos metadados do jar), mas o hash é outro; ou o `.pw.toml` baixa de outro site | Erro |
| **Sinal de programa malicioso conhecido** | Algum sinal da lista foi encontrado | Erro |
| **Marcado pela plataforma** | A CurseForge informa "malware detectado" para o arquivo | Erro |
| **Não deu para conferir** | Sem internet, sem chave da CurseForge ou plataforma fora do ar (a busca de sinais roda mesmo assim) | Aviso, com **Tentar de novo** |
| **Você confiou neste arquivo** | O usuário liberou o arquivo (abaixo) | — (aparece riscado em Problemas, como um aviso ignorado) |

**Conteúdo da página:** no topo, o aviso fixo em linguagem simples: "O Warden não é um antivírus. Ele confere se cada arquivo é igual ao oficial e procura sinais de programas maliciosos já conhecidos em mods. Um mod malicioso novo pode passar sem ser notado. Baixe mods do Modrinth e da CurseForge sempre que puder." Logo abaixo: quando foi a última verificação, a data da **lista de sinais** que veio com esta versão do Warden e **Verificar agora**. Depois, a lista dos arquivos agrupada pelo resultado (os problemas primeiro), com filtro "Só os que pedem atenção" ligado por padrão quando houver algum. Cada linha: mod, arquivo, fonte, resultado e, aberta, a evidência (hash local e oficial, sinal ou ponto de atenção com a classe e o trecho, endereço consultado).

**Ações num achado:** **Remover do pack** (fluxo normal de remover, T06); **Trocar pelo arquivo oficial** quando o mesmo mod e versão existem na plataforma (o `.pw.toml` passa a apontar para o oficial; ponto de segurança, como "substituir um item"); **Confiar neste arquivo…**: diálogo de confirmação que explica o risco ("Se este arquivo tiver um programa malicioso, ele roda no seu computador quando o jogo abrir e no computador de quem jogar o pack"), pede para digitar o nome do mod e grava a confiança **por hash** em `.warden/trust.toml` (versionado com o pack, fora do que vai para os jogadores). Um arquivo novo, mesmo do mesmo mod, volta a ser verificado.

**Quando roda:**
- Ao **adicionar** um arquivo do computador ou um link direto (T08) e ao **importar** (T24): antes de gravar no pack. Com erro de segurança, o diálogo mostra o resultado e só oferece **Cancelar** (o arquivo não entra) ou **Confiar neste arquivo…**.
- Na **Verificação final** do teste (T13), nos jars da instância de teste, antes de abrir o jogo: só os jars novos ou alterados são lidos (cache por hash). Um erro de segurança abre o diálogo de erros do teste **sem** "Testar mesmo assim": as saídas são remover, trocar pelo oficial, confiar ou cancelar.
- Em **Problemas → Verificar agora** e na página, sob demanda.
- **Sempre antes de publicar** (T18), para todos os arquivos da versão; os jars que ainda não estão no cache são baixados antes (com progresso). Publicar fica bloqueado enquanto houver erro de segurança que não foi resolvido nem confiado.

**Lista de sinais:** vem dentro do Warden e é atualizada a cada versão do app (ADR-0041); a página mostra a data dela. Com mais de 180 dias, aparece a informação "A lista de sinais tem mais de 6 meses. Atualize o Warden quando puder." A conferência com o arquivo oficial não depende da lista: quando uma plataforma remove ou marca um arquivo, o Warden fica sabendo na próxima verificação.

**Estados:** verificando (progresso "Conferindo 54 de 128 arquivos"); vazio (pack sem mods: "Nada para conferir ainda."); sem internet (a busca de sinais roda; a conferência fica "Não deu para conferir", com **Tentar de novo**); sem chave da CurseForge (itens da CurseForge ficam "Não deu para conferir", com **Abrir Configurações**).

| CA | Critério |
|---|---|
| CA-T28-01 | Um jar sintético com o padrão do estágio 0 do fractureiser (classe com `URLClassLoader` criado por reflexão, textos montados com `new String(new byte[]{…})` e endereço fixo), inclusive escondido num jar embutido em `META-INF/jars/`, gera "Sinal de programa malicioso conhecido" com a classe e o sinal; o mesmo jar sem o padrão não gera (teste de domínio com jars sintéticos; nenhum malware real no repositório). |
| CA-T28-02 | Num pack com o Sodium do Modrinth, o JEI da CurseForge e um jar local que é o Sodium com um byte alterado, os dois primeiros ficam "Confere com o arquivo oficial" e o terceiro "Não confere com o arquivo oficial", com o hash local e o oficial na evidência (servidores simulados com respostas reais gravadas do `POST /v2/version_files` e do `POST /v1/fingerprints`). |
| CA-T28-03 | Um `.pw.toml` com `[update.modrinth]` cujo `url` aponta para outro site ou cujo hash não é o da versão informada no Modrinth gera "Não confere com o arquivo oficial" (teste de domínio). |
| CA-T28-04 | Pontos de atenção (endereço de webhook do Discord, `Runtime.exec`, IP fixo) num jar local geram o aviso com a classe e o trecho; os mesmos padrões num jar que confere com o arquivo oficial não geram nada (teste de domínio). |
| CA-T28-05 | Nenhum byte de jar sai do computador: durante a verificação, as únicas requisições são os lotes de hashes ao Modrinth e à CurseForge (servidor simulado que registra os corpos das requisições). |
| CA-T28-06 | Com um erro de segurança, o diálogo do Testar não tem "Testar mesmo assim" e o Publicar fica bloqueado; depois de "Confiar neste arquivo" (com o nome digitado), o hash aparece em `.warden/trust.toml`, o achado fica riscado e o teste e a publicação seguem; trocar o arquivo por outro faz a verificação voltar (teste de integração + componente). |
| CA-T28-07 | A segunda verificação de um pack de 300 mods sem mudanças não abre nenhum jar (cache por hash) e termina em menos de 2 s, sem contar a rede; a primeira, com os jars no cache local, termina em menos de 20 s (medido). |
| CA-T28-08 | Sem internet, a busca de sinais roda e a conferência fica "Não deu para conferir"; sem chave da CurseForge, nenhuma requisição vai para a CurseForge e os itens dela ficam "Não deu para conferir" com o motivo (servidores simulados). |
| CA-T28-09 | A página mostra o aviso "O Warden não é um antivírus" e a data da lista de sinais; com a data da lista a mais de 180 dias (relógio simulado), aparece a informação para atualizar o Warden (teste de componente). |

---

### T29 — Manutenção dos mods e substitutos (1.2)

**Objetivo:** perceber cedo quando um mod do pack foi removido, arquivado ou parou de ser atualizado, e achar um substituto, antes que os jogadores fiquem sem conseguir baixar o pack (decisão D28; ADR-0042).

**Onde:** página de detalhe **Manutenção dos mods** dentro de Problemas, com "← Problemas", aberta pela linha "Manutenção dos mods" do painel **Verificações do pack** e pela linha "Manutenção" da saúde do pack. Também: filtro **Sem manutenção** e marca na lista de Mods (T06); bloco **Manutenção** nos detalhes do item (T07), com **Procurar substituto**; **Checagens obrigatórias** do Publicar versão (T18).

**Situações** (uma por mod; vale a mais grave):

| Situação | Como o Warden sabe | Gravidade |
|---|---|---|
| **Arquivo removido** | O arquivo exato do pack não existe mais na plataforma (Modrinth: o hash some do `POST /version_files`; CurseForge: o arquivo some do lote, fica indisponível ou com estado de removido, arquivado, rejeitado ou obsoleto) | Erro: "Os jogadores não vão conseguir baixar este mod." |
| **Removido do Modrinth** / **Removido da CurseForge** | O projeto some do lote ou responde 404; na CurseForge, estado "deletado" ou indisponível | Erro, se o arquivo também sumiu; senão, aviso |
| **Arquivado pelo autor** / **Marcado como abandonado** | Modrinth `status = archived`; CurseForge estado "inativo" ou "abandonado" | Aviso |
| **Sem atualização há mais de 18 meses** | Nenhuma versão nova do projeto (para qualquer Minecraft) nos últimos 18 meses, pela data da versão mais recente | Informação |
| **Sem versão para o Minecraft mais novo** | A versão mais nova do Minecraft que o projeto suporta é mais antiga que a mais nova lançada (catálogo da Mojang) | Informação, só na página e no filtro (ajuda a planejar uma migração); não tira pontos |

Arquivo local e link direto não têm manutenção ("Não se aplica"). A lista curada de mods obsoletos (`obsolete.toml`, T14) continua valendo e aparece junto.

**Quando verifica:** ao **abrir o pack**, junto com a verificação de atualizações (T10), no máximo uma vez a cada 24 h para o Modrinth (com cache local); para a CurseForge, a resposta não pode ser guardada (termos da CurseForge), então a consulta é refeita na primeira abertura do pack em cada execução do Warden (dois lotes: projetos e arquivos) e o resultado fica só em memória. **Sempre antes de publicar** (T18), sem cache. E por **Verificar agora**, na página.

**Conteúdo da página:** grupos por situação, os mais graves primeiro; cada linha com o mod, a situação, a data do último arquivo, a evidência (o que a plataforma respondeu e quando) e as ações **Procurar substituto**, **Remover do pack** e, para as informações, **Ignorar neste pack** (P1 da v1, mesma regra). Texto de apoio: "Um mod sem atualização não está necessariamente quebrado. Muitos mods antigos continuam funcionando."

**Procurar substituto:** troca o conteúdo do painel de detalhes do mod pela lista **Substitutos para <mod>**, com "← Detalhes" (padrão do raio-x). Primeiro, se houver, o **substituto conhecido** da lista curada ("O Embeddium substitui o Rubidium: lista do Warden"). Depois, até 8 candidatos da **mesma plataforma** do mod, buscados pelas mesmas categorias, com versão para o Minecraft e o loader do pack, sem os arquivados, sem os que já estão no pack, ordenados por downloads. Cada candidato mostra **Por que sugerimos** com os motivos reais (categorias em comum, "tem versão para Forge 1.20.1", "atualizado há 3 dias", downloads), mais **Ver detalhes** (pré-visualização da página de descoberta, T08) e **Trocar por este** (adiciona o candidato pelo fluxo normal com dependências, T09, e remove o antigo numa transação só, com ponto de segurança). Texto fixo: "Os substitutos são parecidos pela categoria; confira se fazem o que você precisa." Resultados da CurseForge ficam só em memória.

**Estados:** verificando; tudo em dia ("Nenhum mod com problema de manutenção."); sem internet (usa o último resultado do Modrinth guardado, com a data; a CurseForge fica "Não verificado agora"); sem chave da CurseForge (itens da CurseForge "Não verificado", com **Abrir Configurações**); substitutos vazios ("Nenhum mod parecido com versão para Forge 1.20.1 nesta plataforma.").

| CA | Critério |
|---|---|
| CA-T29-01 | Com servidores simulados (respostas reais gravadas): um projeto do Modrinth ausente do `GET /projects?ids=` e com o hash ausente do `POST /version_files` vira "Arquivo removido" (erro); um projeto com `status = archived` vira "Arquivado pelo autor" (aviso); um mod da CurseForge ausente do `POST /v1/mods/files` vira "Arquivo removido"; com estado 8 vira "Marcado como abandonado" (teste de domínio). O Warden compara o que pediu com o que voltou, porque os lotes omitem itens sem avisar. |
| CA-T29-02 | Verificar 200 mods do Modrinth e 50 da CurseForge usa no máximo 3 requisições ao Modrinth e 2 à CurseForge (servidor simulado contando chamadas). |
| CA-T29-03 | Abrir o pack duas vezes em menos de 24 h consulta o Modrinth uma vez só; nenhuma resposta da CurseForge é gravada em disco (inspeção da pasta de dados depois da sessão); reiniciar o Warden e abrir o pack refaz a consulta à CurseForge. |
| CA-T29-04 | Publicar uma versão com um "Arquivo removido" fica bloqueado com a mensagem e as ações; um "Arquivado pelo autor" só gera aviso (teste de componente + integração com servidor simulado). |
| CA-T29-05 | "Procurar substituto" de um mod do Modrinth faz uma busca com as categorias do mod, a versão e o loader do pack e `disclosure_types!=archived`, não lista o próprio mod nem os que já estão no pack, e cada candidato mostra pelo menos dois motivos verdadeiros (servidor simulado conferindo a consulta). |
| CA-T29-06 | "Trocar por este" adiciona o candidato com as dependências e remove o antigo numa transação só; uma falha simulada no meio não deixa o pack com os dois nem sem nenhum; existe um ponto de segurança "antes de trocar <antigo> por <novo>" (teste de integração com o packwiz real). |

---

### T30 — Travamento de um jogador (1.2)

**Objetivo:** quando um jogador manda o log de um travamento, descobrir qual versão do pack ele usa, por que travou e o que fazer, com o mesmo diagnóstico dos seus testes (decisão D29; ADR-0043).

**Onde:** página de detalhe **Travamento de um jogador** dentro de Problemas, com "← Problemas", aberta pelo botão **Analisar travamento de um jogador…** (topo de Problemas e bloco Travamentos, T14). Cada análise vira uma linha em **Travamentos**, com a origem **Jogador**, agrupada pela causa junto com os travamentos dos seus testes ("Travou 3 vezes: 2 nos seus testes, 1 de jogador"). No ✦ Sensor Sculk, "Começar pelo" ganha **Travamento de um jogador (link ou arquivo)**.

**Entrada:** um campo que aceita o **link** ou o **próprio texto** do log colado, e **Escolher arquivos…** (ou arrastar), aceitando vários de uma vez: `latest.log`, `debug.log`, crash report e `packwiz.json` da pasta do jogo. O Warden não lê os arquivos próprios do Crash Assistant (como o `modlist.txt`; ADR-0033): o link que o Crash Assistant mostra é o log do próprio jogo, guardado no mclo.gs, e esse o Warden lê. Texto fixo de ajuda: "Peça ao jogador o link que o Crash Assistant mostra quando o jogo trava, ou o arquivo crash-reports/crash-….txt. Se ele mandar também o packwiz.json da pasta do jogo, o Warden acha a versão exata."

**Links aceitos** (o download é feito pelo Warden, só por HTTPS, só texto, até 10 MB):

| Serviço | Formatos de link | De onde vem o texto |
|---|---|---|
| mclo.gs (usado pelo Crash Assistant, pelo Prism Launcher e pelo app do Modrinth) | `mclo.gs/<id>`, `gnomebot.dev/paste/mclogs/<id>`, `p.kdan.dev/<id>`, `paste.kostromdan.dev/mclogs/<id>` | `api.mclo.gs/1/raw/<id>` |
| Pastebin | `pastebin.com/<id>` | `pastebin.com/raw/<id>` |
| paste.ee | `paste.ee/p/<id>` | `paste.ee/r/<id>` |
| Gist do GitHub | `gist.github.com/<usuário>/<id>` | o arquivo cru do gist |
| 0x0.st, hst.sh, paste.gg | links desses serviços | o próprio arquivo, `/raw/<id>` e a API do paste.gg |

Outros links: "O Warden não sabe ler links deste site. Peça o arquivo ao jogador ou cole o texto aqui." Link do hastebin.com: "Este serviço exige login para ler. Peça outro link ou o arquivo." Link expirado (o mclo.gs apaga depois de 90 dias sem acesso): "Este log não existe mais no mclo.gs. Peça um link novo ao jogador."

**Dados pessoais:** antes de mostrar ou guardar, o texto passa pela mesma redação do diagnóstico (ARCHITECTURE §9.4) e, além disso, troca o **nome do jogador** (`Setting user:`, `--username`, nomes em listas de jogadores) por `<jogador>` e o nome da pasta da instância por `<instância>`. O Warden guarda **só a cópia sem dados pessoais**, nos dados do Warden, por pack (nunca na pasta do pack). O mclo.gs já esconde IPs e caminhos de usuário, mas não o nome do jogador; o Warden não confia nisso e redige de novo. Versões que o mclo.gs mascarou (`**.**.**.**`, ou com `∙` no lugar do ponto) são tratadas como "versão escondida" na comparação.

**Qual versão do pack o jogador usa**, nesta ordem de confiança:
1. `packwiz.json` (gravado pelo packwiz-installer na pasta do jogo): o hash do `pack.toml` que o jogador recebeu é comparado com o de cada versão publicada. **Exata**.
2. **Nome dos arquivos** dos mods (crash report e `latest.log` do Forge e do NeoForge, tabela do Forge 1.12.2, linha `FML` do 1.7.10, lista do Prism), comparado com o `filename` dos `.pw.toml` de cada versão salva.
3. **ID e versão de cada mod** (Fabric, que não informa o nome do arquivo), comparados com os metadados dos jars de cada versão (do cache; os que faltam são baixados, com progresso).

Antes, o Warden confere a versão do Minecraft e o loader do log; o loader, o Minecraft, o Java e os jars embutidos não entram na conta. Só as versões salvas com o mesmo Minecraft e loader são candidatas (as 20 mais recentes). O resultado diz a versão e quanto confere ("126 de 128 mods conferem"), com a lista do que é diferente: mods **a mais no jogador**, **faltando no jogador** e **com outra versão**.

**Casos:**
- **Versão identificada** (tudo confere, ou só faltam mods opcionais desligados): "O jogador usa a versão 1.4.2 (publicada em 28/09)."
- **Versão próxima** (90% ou mais conferem): "Parece a versão 1.4.2, com 3 diferenças." Mods que o jogador acrescentou viram um achado próprio ("O jogador tem 2 mods que não são do pack: OptiFine, …"), porque costumam ser a causa.
- **Versão antiga:** "O jogador está na 1.4.0; a versão atual é a 1.5.0." Quando a mesma causa aparece em Travamentos como "não voltou a acontecer desde a 1.4.4", a página diz "Isso parece já corrigido na 1.4.4. Peça ao jogador para atualizar."
- **Pack desconhecido** (menos de 50% conferem em todas as versões, ou outro Minecraft ou loader): "Este log não parece ser deste pack (só 12 de 128 mods conferem)." ou "Este log é de Minecraft 1.21.1 com NeoForge; o pack é 1.20.1 com Forge." O Warden não força uma versão; a análise do travamento continua, sem os dados do pack.
- **Log incompleto** (sem lista de mods, cortado ou com versões escondidas): "O log não traz a lista de mods; não deu para saber a versão." O diagnóstico roda mesmo assim; a confiança baixa aparece na tela.

**Resultado:** a versão (acima); **Por que travou** com o mesmo catálogo de padrões, as mesmas evidências (arquivo e linha da cópia redigida) e as mesmas correções do resultado do teste (T13, T14), aplicadas ao pack atual; quando a causa não aparece, **✦ Conversar com o Sculk** (consentimento uma vez por conversa, cada envio visível, propostas com **Aplicar**, exatamente como em T14; a IA recebe o log redigido e a versão identificada, e pode comparar com o pack atual) e **Encontrar o mod culpado** (no seu computador, com o pack atual). Ações: **Ver o log** (a cópia redigida, com as linhas da evidência marcadas), **Apagar esta análise**.

**Estados:** baixando o log; lendo e comparando (progresso); erro de link (os textos acima); sem internet ("Sem conexão com a internet. Escolha o arquivo em vez do link."); arquivo que não é log ("Este arquivo não parece um log do Minecraft.").

| CA | Critério |
|---|---|
| CA-T30-01 | Cada formato de link da tabela vira a requisição certa (`mclo.gs/abc`, `gnomebot.dev/paste/mclogs/abc` e `p.kdan.dev/abc` → `api.mclo.gs/1/raw/abc`; `pastebin.com/xyz` → `/raw/xyz`; `paste.ee/p/xyz` → `/r/xyz`); `http://` é recusado; um site fora da lista e o hastebin.com mostram as mensagens certas sem requisição (teste de domínio + servidor simulado). |
| CA-T30-02 | Com logs reais do corpus (crash report do Forge 1.20.1 com `Mod List:`, `latest.log` do Fabric com `Loading N mods:`, crash report do Forge 1.12.2 com a tabela de estados e do 1.7.10 com a linha `FML`), a versão salva certa de um pack de teste com 5 versões é identificada; com o `packwiz.json`, a identificação é exata pelo hash do `pack.toml` (teste de domínio com logs reais, origem anotada). |
| CA-T30-03 | Um log da versão 1.4.0 num pack em 1.5.0 mostra "versão antiga" e as diferenças; um log com 12 de 128 mods conferindo mostra "não parece ser deste pack" e não escolhe versão; um log de outro Minecraft ou loader mostra a mensagem certa; um log cortado antes da lista mostra "não deu para saber a versão" e ainda roda o diagnóstico (teste de domínio). |
| CA-T30-04 | Num log com `C:\Users\Maria\…`, `Setting user: Fulano_123`, `--username Fulano_123`, um IPv4 e o nome da instância, nada disso aparece na tela, na cópia guardada nem no texto enviado à IA (teste de varredura da cópia guardada e do corpo enviado ao Gemini simulado). |
| CA-T30-05 | Versões mascaradas pelo mclo.gs (`**.**.**.**` e `1∙20∙1`) não fazem um mod contar como diferente: contam como "versão escondida" (teste de domínio). |
| CA-T30-06 | A análise aparece em Problemas → Travamentos com a origem "Jogador", agrupada pela assinatura com os travamentos dos testes que tiveram a mesma causa; apagar a análise remove a cópia guardada; nada é criado na pasta do pack (teste de integração com hash da pasta). |
| CA-T30-07 | "✦ Conversar com o Sculk" a partir de um travamento de jogador passa pelo mesmo consentimento; cancelar não faz nenhuma requisição; o texto inicial mostrado é o enviado, byte a byte (servidor simulado do Gemini). |

---

### T31 — Notas e grupos de mods (1.2)

**Objetivo:** lembrar por que cada mod está no pack e organizar a lista em grupos seus (Performance, Geração de mundo, Qualidade de vida…), sem mexer no que vai para os jogadores (decisão D30; ADR-0044).

**Onde:** na seção **Mods** (T06) e nos **detalhes do item** (T07); o diálogo **Grupos do pack** abre pelo menu ⋯ da seção Mods; a opção das notas no resumo fica no **Salvar versão** (T16) e no **Publicar versão** (T18).

**Nota:** um texto curto (até 200 caracteres) por item, no bloco **Nota e grupos**, no topo dos detalhes, com a dica "Por que este mod está no pack?". Na lista, a nota aparece na segunda linha da linha do mod, no lugar da descrição (com o ícone de nota), e a busca da lista também procura nas notas. Quando o Warden adiciona um mod por causa de outro (dependência), a nota fica vazia e o bloco mostra "Por que está no pack" automático (T07) como dica.

**Grupos:** criados pelo usuário, com nome (até 32 caracteres, sem repetir). Um mod pode estar em vários grupos. Na lista: até dois grupos ao lado do nome (com "+1" quando houver mais); caixa **Agrupar por: Tipo · Grupo · Nenhum** (padrão Tipo, o comportamento da v1); filtro **Grupo** (caixas de seleção, com "Sem grupo"); na barra de seleção, **Pôr no grupo ▾** (marcar e desmarcar grupos para os itens selecionados, com "Novo grupo…"). No agrupamento por Grupo, um mod em dois grupos aparece nos dois e a seleção conta o mod uma vez. O diálogo **Grupos do pack** lista os grupos com a quantidade de mods, **Renomear**, **Apagar** (os mods continuam no pack; só saem do grupo) e **Novo grupo**.

**Onde fica guardado:** no arquivo `.warden/mods.toml` do pack (versionado com o pack, fora do índice do packwiz e, portanto, fora do que vai para os jogadores e para o GitHub). Os campos não vão para o `.pw.toml` porque o packwiz apaga campos desconhecidos sempre que regrava um metafile (verificado no commit fixado: `pin`, `update`, `rehash` e `add` reescrevem o arquivo inteiro; só o `refresh` não toca nele; ADR-0044). Cada entrada é ligada ao item pelo caminho do `.pw.toml` e pelo projeto (Modrinth ou CurseForge), para sobreviver a atualizações, trocas de versão e renomeações do arquivo. Mudar notas e grupos conta como alteração não salva (aparece em Histórico como "Notas e grupos") e volta com "Voltar para esta versão". Remover um mod remove a nota dele na mesma transação; os grupos ficam.

**No resumo da versão:** a caixa **Incluir as notas dos mods no resumo** (desmarcada por padrão; o Warden lembra a última escolha por pack) acrescenta a nota de cada item adicionado ou removido ("Sodium 0.6.0 (Modrinth): deixa o jogo mais leve"). Texto de apoio: "As notas são suas. Marque só se puderem ir para os jogadores." O Publicar versão tem a mesma caixa para as notas da versão.

**Para a IA:** as notas entram na lista de mods que a IA pode consultar numa conversa, e o diálogo de consentimento passa a dizer isso ("nome, versão, lado e nota de cada mod").

**Estados:** nenhum grupo ainda ("Crie grupos para juntar mods pelo assunto, como Performance ou Geração de mundo." com **Novo grupo**); filtro sem resultado ("Nenhum mod no grupo Geração de mundo." com **Limpar filtro**); `.warden/mods.toml` ilegível (a lista funciona sem notas e grupos, com o aviso "Não foi possível ler as notas e os grupos do pack." e **Ver detalhes**).

| CA | Critério |
|---|---|
| CA-T31-01 | Escrever uma nota grava só em `.warden/mods.toml`; o `.pw.toml` não muda; o `packwiz refresh` seguinte não põe `.warden/mods.toml` no `index.toml` (teste de integração com o packwiz real). |
| CA-T31-02 | A nota e os grupos de um mod continuam depois de atualizar o mod pelo Warden, de trocar a versão e de renomear o `.pw.toml` (ligação pelo projeto); remover o mod apaga a entrada dele (teste de integração). |
| CA-T31-03 | Criar, renomear e apagar grupos funciona; apagar um grupo não remove nenhum mod; "Agrupar por Grupo" mostra um mod de dois grupos nos dois, e selecionar os dois conta 1; o filtro "Sem grupo" mostra só os sem grupo (teste de componente). |
| CA-T31-04 | Com "Incluir as notas dos mods no resumo" marcado, o resumo e o `CHANGELOG.md` trazem a nota dos itens adicionados e removidos; desmarcado, não trazem; as notas publicadas só aparecem se a caixa do Publicar estiver marcada (teste de domínio + componente). |
| CA-T31-05 | Mudar uma nota faz "Notas e grupos" aparecer em Alterações não salvas; "Voltar para esta versão" restaura as notas daquela versão (teste de integração). |
| CA-T31-06 | Com 500 mods, todos com nota e grupo, a lista continua fluida (meta do CA-T06-05) e a busca encontra um texto que só existe numa nota (teste de desempenho e de componente). |

---

### T32 — Itens repetidos entre mods (1.2)

**Objetivo:** avisar quando vários mods adicionam o mesmo material (por exemplo, quatro mods com o próprio lingote de cobre) e sugerir a solução certa para a versão do pack (decisão D31; ADR-0046). É um **conselho**: nada vai quebrar, mas o jogador acaba com itens que parecem iguais e não empilham, e com veios de minério demais.

**Onde:** página de detalhe **Itens repetidos entre mods** dentro de Problemas, com "← Problemas", aberta pela linha "Itens repetidos entre mods" do painel **Verificações do pack**. Não aparece entre os erros e avisos; conta pouco na saúde do pack (abaixo).

**Como o Warden descobre** (lendo os jars, sem abrir o jogo; roda na passagem completa do diagnóstico e usa o mesmo cache por hash):
- **Minecraft 1.13 em diante, com confiança:** tags de material nos jars: `data/forge/tags/items/<tipo>/<material>.json` (Forge 1.13 a 1.20.x), `data/c/tags/items/<material>_<tipo>s.json` (convenção antiga do Fabric) e `data/c/tags/item/<tipo>/<material>.json` (Fabric 1.20.5+ e NeoForge 1.21). Quando itens de dois ou mais mods (pelo namespace do ID) estão na mesma tag de lingote, pepita, pó, placa, minério, minério bruto ou bloco, há repetição. Itens do próprio Minecraft contam como um mod (o cobre do jogo mais o cobre de um mod já é repetição).
- **Minério gerado:** `data/<mod>/worldgen/configured_feature/*` e `placed_feature/*` com minério, ligados ao bioma por `forge/biome_modifier` ou `neoforge/biome_modifier`. No Fabric a ligação é feita em código; ali o Warden diz "provavelmente gera minério".
- **Confiança média:** nomes de modelos e de itens no arquivo de idioma (`item.<mod>.copper_ingot` e `item.<mod>.ingot_copper`).
- **1.7.10 e 1.12.2, só como "provável":** o dicionário de minérios é registrado em código; o Warden lê as chaves dos arquivos de idioma que trazem o nome do dicionário (`ingotTin`) e os JSON de geração de minério conhecidos (como os da CoFH). O que é feito só em código, ou por scripts do KubeJS e do CraftTweaker, fica de fora, e a página diz isso.
- A lista de materiais e os sinônimos ficam em dados versionados (`materials.toml`).

**Conteúdo da página:** um material por linha ("Cobre: 4 mods têm o próprio lingote · 3 geram minério"), com a lista recolhível dos mods e o ID de cada item (`mekanism:ingot_copper`), a marca "gera minério" ou "só item", a evidência (o arquivo do jar) e a confiança (certa ou provável). No topo, a **solução para a versão do pack**, vinda de dados versionados (`unifiers.toml`), com o botão que adiciona pelo fluxo normal (T08/T09):
- Forge 1.18.2 a 1.20.1, NeoForge 1.20.1 e 1.21.1, Fabric 1.18.2 a 1.21.1: **AlmostUnified** ("faz os mods usarem um item só: reescreve as receitas e esconde os repetidos no JEI"). No NeoForge 1.21.1 ele também pode desligar os minérios repetidos (opção `world_gen_unification`); nas outras versões, não unifica minério, e a página diz isso.
- Forge 1.7.10 e 1.12.2: **UniDict** (receitas e máquinas pelo dicionário de minérios), com a ressalva de que está sem atualização desde 2021 e não mexe na geração de minério.
- Forge 1.16.5 e versões sem unificador mantido: explicação de que não há um unificador mantido e de que a saída é desligar o minério repetido nas configs dos mods ou usar scripts (KubeJS), com o link "Ver os mods de unificação desta versão" para a página de descoberta.
- Geradores de material (JAOPCA, Emendatus Enigmatica) aparecem com a nota "gera materiais, não unifica".

Com um unificador no pack, a linha vira **Unificado pelo AlmostUnified** (ok) e mostra onde fica a config (`config/almostunified/`); no NeoForge 1.21.1, diz se a unificação de minério está ligada, lendo a config.

**Na saúde do pack:** categoria **"Itens repetidos"**, com **−1 por material com minério gerado por 2 ou mais mods**, sem unificador que resolva a geração, e **teto de −3**; materiais repetidos só como item não tiram pontos. Motivo: a nota resume o risco de o pack não funcionar ou incomodar quem joga; itens repetidos não travam nada, mas minério em dobro afeta todos os mundos e é difícil de desfazer depois que o mundo foi gerado.

**Estados:** verificando; nada repetido ("Nenhum material repetido entre os mods do pack."); antes do primeiro teste ("A verificação lê os arquivos dos mods. Faça um teste ou clique em Verificar agora."); pack 1.7.10/1.12.2 (aviso de que a leitura é aproximada nessas versões).

| CA | Critério |
|---|---|
| CA-T32-01 | Com os jars de teste do corpus (Mekanism e outro mod com estanho em Forge 1.20.1; Mekanism NeoForge 1.21.1; Tech Reborn Fabric 1.20.1), o estanho aparece repetido com os IDs certos e a marca "gera minério" a partir do `configured_feature` e do `biome_modifier`; no Fabric, "provavelmente gera minério" (teste de domínio com jars reais, origem anotada). |
| CA-T32-02 | As três convenções de tag (`forge:ingots/tin`, `c:tin_ingots`, `c:ingots/tin` na pasta `tags/item`) são reconhecidas como o mesmo material (teste de domínio). |
| CA-T32-03 | A solução sugerida segue `unifiers.toml`: AlmostUnified em Forge 1.20.1, NeoForge 1.21.1 e Fabric 1.20.1; UniDict em Forge 1.12.2; explicação sem unificador em Forge 1.16.5; com o AlmostUnified no pack, a linha vira "Unificado pelo AlmostUnified" (teste de domínio + componente). |
| CA-T32-04 | Na saúde, 2 materiais com minério repetido e 3 só com itens repetidos tiram 2 pontos; 5 materiais com minério tiram 3 (teto); com o AlmostUnified no NeoForge 1.21.1 e `world_gen_unification` ligado, não tiram nada (teste de domínio da nota). |
| CA-T32-05 | Itens repetidos nunca aparecem como erro ou aviso, nunca bloqueiam o teste nem a publicação (teste de componente). |

---

### T33 — Desempenho entre versões (1.2)

**Objetivo:** ver se o pack ficou mais pesado de uma versão para outra, com números de testes que podem ser comparados de verdade (decisão D32; ADR-0047).

**Onde:** página de detalhe **Desempenho entre versões** dentro do Histórico (T17), com "← Histórico". No Histórico, o bloco **Desempenho entre versões** resume em uma linha ("1.5.0 abre em 2 min 6 s, 21% mais lenta que a 1.4.2 · Ver desempenho entre versões") e leva à página. O resultado do teste (T13) mostra o aviso **Esta versão está mais pesada** quando o critério abaixo se cumpre, com o link para a página. A linha "Desempenho" da saúde do pack (T14) passa a usar o mesmo critério. O bloco **Desempenho do último teste** da seção Problemas (T14 item 4) já usa o critério na v1, sobre as sessões gravadas do Testar (`warden-perf::heavier`, função pura com a tabela da CA-T33-03; a versão de cada teste é a do `pack.toml` quando a árvore testada não tinha alterações não salvas).

**O que cada teste guarda** (a v1 já grava, ganchos da L-10 e da L-04; ARCHITECTURE §21): tempo até o jogo carregar e até entrar no mundo (quando entrou), pico da RAM do processo, pico da memória do jogo depois das coletas (quando houver leitura, P1 da v1), o perfil do teste (nome e uma assinatura dos ajustes: memória, Java, argumentos, janela, "ao abrir o jogo"), a **impressão do computador** (processador, quantidade de núcleos, memória total, placa de vídeo e versão do Windows, reduzidos a um código; só local), o modo do teste, a árvore do pack testada e se foi a **primeira abertura** depois de preparar o Minecraft ou recriar a instância (caches frios). Quando um perfil do spark foi salvo nesse teste (T13), também o tempo médio por tick e o pior 5% dos ticks. Essas linhas ficam nos dados do Warden, neste computador, e não são apagadas pela poda das sessões (T14).

**Testes comparáveis:** só entram testes no modo normal que chegaram a carregar, com o **mesmo perfil do teste** (mesma assinatura) e **neste computador** (mesma impressão), fora a primeira abertura. Testes "com perfil de desempenho" ficam de fora (o registro detalhado deixa o carregamento mais lento). Cada teste é atribuído à versão salva cuja árvore é igual à testada; testes de alterações não salvas aparecem só como "Agora (não salvo)", nunca como uma versão.

**Conteúdo da página:**
- Seletores (caixas de seleção, não abas): **Mostrar: Tempo para abrir · Memória máxima · Tempo por tick** (o último só quando houver dados do spark) e **Perfil do teste** (padrão: o perfil ativo).
- **Gráfico de barras**, uma barra por versão salva (as 12 mais recentes, da mais antiga à mais nova), com o valor da **mediana** dos testes comparáveis e a quantidade de testes ("3 testes"). Versão sem teste comparável aparece vazia, com "sem testes comparáveis". A barra da versão mais pesada que a anterior leva o selo de aviso com ícone e palavra (nunca só cor). Logo abaixo, a mesma informação em **tabela** (versão, data, mediana, testes, diferença para a anterior), que é também o que o leitor de tela lê.
- Linha "N testes ficaram de fora" com **Ver por quê** (lista: outro perfil, outro computador, primeira abertura, travou antes de carregar, perfil de desempenho).
- Texto fixo: "Os números vêm só dos seus testes neste computador. Nada disso sai do seu computador."

**Critério de "mais pesada"** (comparando a versão V com a versão salva anterior U que tenha testes comparáveis): **tempo para abrir** com mediana pelo menos **20% maior e 10 s a mais**; ou **memória máxima** pelo menos **20% maior e 512 MB a mais**; ou **tempo por tick** (quando as duas têm dados do spark) pelo menos **25% maior e 5 ms a mais**. É preciso ter **pelo menos 2 testes comparáveis em cada versão**; com menos, o Warden mostra "Poucos testes para comparar. Teste de novo para confirmar." e não dá o aviso. O aviso diz os números ("Abre em 2 min 6 s, 21% mais lenta que a 1.4.2 (1 min 44 s)") e sugere **Testar com perfil de desempenho** para ver o que mais pesa.

**Estados:** carregando (esqueleto do gráfico); vazio ("Ainda não há testes comparáveis. Cada teste normal deste pack entra aqui." com **▶ Testar**); só uma versão com testes ("Salve outra versão e teste para comparar."); perfil sem testes ("Nenhum teste com o perfil PC fraco neste computador.").

| CA | Critério |
|---|---|
| CA-T33-01 | Cada teste normal grava uma linha de métricas com os tempos, o pico de RAM, o perfil (nome e assinatura), a impressão do computador, a árvore do pack e a marca de primeira abertura; a linha continua lá depois de a poda apagar a sessão (teste com 40 sessões sintéticas). |
| CA-T33-02 | O gráfico mostra, para cada versão salva, a mediana dos testes comparáveis e a contagem; testes com outro perfil, outro computador, modo diferente, primeira abertura ou que travaram antes de carregar ficam de fora e aparecem em "Ver por quê" com o motivo (teste de domínio + componente). |
| CA-T33-03 | Tabela de casos: 1.4.2 com 100, 104 e 98 s e 1.5.0 com 125 e 128 s (mesmo perfil e computador) gera o aviso "mais lenta"; 1.5.0 com um teste só gera "Poucos testes para comparar"; 1.5.0 com 110 e 112 s (+8%) não gera aviso; memória de 5,0 GB para 5,4 GB (+8%, +400 MB) não gera aviso (teste de domínio). |
| CA-T33-04 | Nenhuma métrica é gravada na pasta do pack nem enviada pela rede (inspeção da pasta do pack e servidor simulado que reprova qualquer requisição durante o uso da página). |
| CA-T33-05 | O gráfico tem a tabela equivalente, os selos de aviso têm ícone e palavra, e a página passa no `axe` sem violações (teste de componente). |

### Relatar problema (UI-02)

**Objetivo:** o dono relata um problema do Warden sem sair do app, com o que for preciso para achar a causa, e confere tudo antes de enviar. O relato vira uma **issue do GitHub já preenchida** no repositório do Warden, com o rótulo `relato-do-dono`; o orquestrador lê essas issues e despacha as correções. Tarefa fora do plano original, pedida pelo dono no uso real (ROADMAP UI-02).

**Onde:** botão **Relatar problema** (ícone e texto, com dica) sempre à mão: na barra de título própria do Warden no Windows (UI-01), antes dos botões da janela; no Linux, onde a janela usa a barra do sistema, no rodapé, ao lado de Tarefas. Atalho **Ctrl+Shift+E** em qualquer tela (o F1 fica livre para uma ajuda futura; o Ctrl+Shift+E não é usado pelo WebView2 nem pelo WebKitGTK).

**Diálogo:**

- **Título** (obrigatório; sem ele, **Abrir no GitHub** fica desabilitado e o campo diz por quê), **O que você fez**, **O que aconteceu** e **O que você esperava** (opcionais) e a caixa **Incluir os registros do app** (marcada).
- **Coletado pelo Warden** (mostrado, sem edição): versão e commit do app; sistema e versão ("Windows 11 (10.0.26100.4061)"); a tela em que o diálogo abriu, nos termos da interface ("Pack › Mods"); o pack aberto (nome, versão do Minecraft, loader e versão); o último erro mostrado (a frase de qualquer aviso ou toast de erro e, quando vem de um erro do app, o código `domínio.CÓDIGO`); e, com a caixa marcada, as últimas linhas dos registros do Warden.
- **Pré-visualização** com o título e o texto exatos que vão para o GitHub, depois da redação (ARCHITECTURE §9.4): pastas pessoais, nomes do usuário, do jogador e do computador, e-mails, IPs, chaves nos formatos conhecidos e os valores reais das chaves guardadas viram marcadores (`<usuário>`, `<segredo>`…).
- Aviso: "Este repositório é público: o relato fica visível para qualquer pessoa." e a dica de colar um print direto na issue, no GitHub.

**Envio:** **Abrir no GitHub** abre no navegador padrão a página de issue nova do repositório com `title`, `body` e `labels=relato-do-dono`; quem envia é o dono, na página do GitHub. Nada sai do computador antes desse clique. O endereço tem no máximo 7.500 caracteres: se não couber, saem primeiro as linhas mais antigas do registro (marcadas com "… (linhas anteriores cortadas)"); se nem sem registro couber, o fim do texto é cortado. Quando algo foi cortado, a tela avisa antes e, no clique, o relato completo vai para a área de transferência para o dono colar na issue.

| CA | Critério |
|---|---|
| CA-UI02-01 | O botão aparece em todas as telas (barra de título no Windows, rodapé no Linux) com dica que cita o atalho; o diálogo tem os quatro campos e a caixa marcada; sem título, **Abrir no GitHub** fica desabilitado; foco no título do diálogo ao abrir, rótulos ligados aos campos e Esc fecha; ao fechar, o foco volta ao botão (ou, aberto pelo atalho, ao que estava focado antes); sem violação séria do `axe` (componente e E2E). |
| CA-UI02-02 | O endereço aberto é a página de issue nova do repositório do Warden (uma constante só no código), com o título e o corpo idênticos aos da pré-visualização e `labels=relato-do-dono`; o comando de abrir recusa qualquer outro endereço (teste de backend e E2E com a abertura interceptada). |
| CA-UI02-03 | Com um registro grande, o endereço fica com no máximo 7.500 caracteres, as linhas que ficam são as mais novas e a marca de corte aparece; o relato completo vai para a área de transferência e a tela diz que dá para colar na issue (teste de backend e de componente). |
| CA-UI02-04 | Um registro com o caminho da pasta do usuário, uma chave no formato da CurseForge (`$2a$…`), um `AIza…`, um `ghp_…`, o nome do computador e o valor real de uma chave do cofre não deixa nenhum desses textos no título, no corpo nem no endereço, codificado ou não (teste de backend e E2E). |
| CA-UI02-05 | O atalho Ctrl+Shift+E abre o diálogo de qualquer tela; o coletado mostra a tela em que ele abriu, nos termos da interface, e o último erro mostrado antes de abrir (componente e E2E). |

#### Redesenho da UI-03 (categoria, descrição única e print da janela)

Pedido do dono depois de usar a UI-02, pelo protótipo aprovado "Relatar problema, versão 2" (ROADMAP UI-03). **O envio não muda**: "Abrir no GitHub" abre a issue nova já preenchida no navegador; lá o dono cola os prints e clica em "Submit new issue". Nada de API do GitHub nem login.

- **Cabeçalho:** ícone, "Relatar problema", a linha "Vira uma issue no GitHub já preenchida. Lá você cola os prints e envia." e o atalho Ctrl+Shift+E à direita.
- **Categoria** (obrigatória, no topo): 5 blocos selecionáveis num grupo de rádio, cada um com ícone, nome e uma linha: **Erro** ("Algo quebrou ou deu erro"; vem marcada), **Visual ou texto** ("Aparência, texto errado"), **Lentidão** ("Demora ou trava"), **Sugestão** ("Ideia ou melhoria") e **Outro** ("Qualquer outra coisa"). A categoria abre o corpo da issue (`## Erro`) e vira o rótulo `categoria: <nome em minúsculas>`, que vai no endereço junto com `relato-do-dono` (`labels=relato-do-dono,categoria: erro`, codificado). Os cinco rótulos já existem no repositório.
- **Título** (obrigatório), com a dica que muda com a categoria (Erro: "Uma frase com o problema. Exemplo: "O Testar fecha sem abrir o jogo"."; Visual ou texto: "Onde está e o que está estranho. Exemplo: "Botão cortado na tela de Exportar"."; Lentidão: "O que ficou lento. Exemplo: "Abrir um pack com 300 mods demora 1 minuto"."; Sugestão: "A ideia numa frase. Exemplo: "Filtrar os mods por lado (cliente ou servidor)"."; Outro: "Uma frase com o assunto.").
- **Descrição** (opcional, uma só, até 4.000 caracteres, com contador), **no lugar dos três campos da UI-02** ("O que você fez", "O que aconteceu", "O que você esperava"). O texto de exemplo muda com a categoria (Erro: "O que você fez, o que apareceu na tela e o que esperava que acontecesse."; Visual ou texto: "Em que tela está, o que aparece e como deveria aparecer."; Lentidão: "O que você fez, quanto tempo levou e o tamanho do pack."; Sugestão: "O que você gostaria que o Warden fizesse e por quê."; Outro: "Conte o que quiser."). Vazia, o corpo diz "_Sem descrição._".
- **Incluir os registros do app** (marcada), como na UI-02.
- **Copiar um print desta tela** (desmarcada, selo "novo"): no clique em "Abrir no GitHub", o diálogo some, o Warden tira o print **só da própria janela** (a tela onde o problema está; nunca a tela inteira nem outras janelas), o diálogo volta, a imagem vai para a área de transferência e só então o navegador abre. Se o print falhar, a issue abre mesmo assim e o aviso diz que o print não foi copiado. O print é uma imagem e não passa pela redação: o dono vê o que colou antes de enviar. No Linux, a captura usa o X11 (sem ele, num Wayland puro, o print falha e o aviso diz isso).
- **Conflito com o relato cortado:** a área de transferência guarda uma coisa só. Sem o print, o relato completo vai para ela, como na UI-02. Com o print, ele fica com a área de transferência e o aviso final **fica na tela** (não some sozinho) com o botão **Copiar relato completo**. Se a área de transferência recusar o texto, o aviso também ganha esse botão. Nenhum dos dois se perde.
- **Como fica o envio:** três passos numerados à vista: **1 Abrir no GitHub** ("A issue abre no navegador com tudo preenchido."), **2 Colar os prints** ("Ctrl+V na caixa de texto da issue."), **3 Submit new issue** ("O relato chega para o orquestrador na hora.").
- **Recolhidos:** "O que o Warden coleta sozinho" (versão e commit, sistema, tela, pack aberto, último erro mostrado, registros) e "Ver como a issue vai ficar" (título, rótulos e corpo exato, já redigido, como a pré-visualização da UI-02).
- **Rodapé:** "O repositório é público: o relato fica visível para qualquer pessoa." pequeno à esquerda; **Cancelar** e **Abrir no GitHub** (primário, ícone de link externo, desabilitado sem título) à direita. A dica de colar o print na issue deixa de ser uma linha solta: virou o passo 2.
- **Aviso depois de abrir:** "Relato aberto no navegador" / "Cole os prints (Ctrl+V) e clique em "Submit new issue"."; com o print copiado, "Cole o print (Ctrl+V) na issue…"; com o print que falhou, "O print não foi copiado…"; com o relato cortado, o texto diz onde está o relato completo.

**O que muda nos CAs da UI-02:** no CA-UI02-01, "os quatro campos" passam a ser a categoria, o título e a descrição (CA-UI03-01 a CA-UI03-03); no CA-UI02-02, o endereço leva `labels=relato-do-dono,categoria: <nome>` (CA-UI03-01); no CA-UI02-03, com o print marcado, a área de transferência fica com o print e o relato completo vai pelo botão do aviso (CA-UI03-05). O resto dos CAs da UI-02 continua valendo como está.

| CA | Critério |
|---|---|
| CA-UI03-01 | A categoria é um grupo de rádio com as 5 opções (nome, ícone e linha), Erro marcada ao abrir; a escolhida abre o corpo (`## <Categoria>`) e o endereço leva `labels=relato-do-dono,categoria: <nome em minúsculas>`, codificado, em todas as cinco (teste de backend, componente e E2E com a abertura interceptada). |
| CA-UI03-02 | A dica do título e o exemplo da descrição mudam com a categoria, com os textos acima, nas cinco (componente). |
| CA-UI03-03 | Há uma descrição só (opcional, até 4.000 caracteres, com contador); os três campos da UI-02 não existem mais, nem no diálogo nem no corpo; descrição vazia vira "_Sem descrição._"; o corte continua respeitando 7.500 caracteres com qualquer categoria (teste de backend e componente). |
| CA-UI03-04 | Com "Copiar um print desta tela" marcada, a captura acontece com o diálogo escondido, antes de o navegador abrir, e o diálogo volta depois; o print é só da janela do Warden e vai para a área de transferência; se a captura falhar, a issue abre mesmo assim e o aviso diz que o print não foi copiado (teste de backend com captura e área de transferência simuladas, componente e E2E, que confere o print gravado pelo app de debug). |
| CA-UI03-05 | Com o print marcado e o relato cortado, o texto completo não sobrescreve o print: o aviso final fica na tela até a pessoa fechar, com o botão "Copiar relato completo", que copia o texto inteiro; se a área de transferência recusar o texto (sem print), o aviso também ganha o botão (componente). |
| CA-UI03-06 | Os três passos do envio aparecem numerados, à vista, com os textos acima (componente e E2E). |
| CA-UI03-07 | "O que o Warden coleta sozinho" e "Ver como a issue vai ficar" começam recolhidos e abrem pelo teclado; a pré-visualização mostra o título, os dois rótulos e o corpo exatos que vão no endereço (componente e E2E). |
| CA-UI03-08 | Acessibilidade: a categoria tem legenda e cada opção tem nome (o da categoria) e descrição (a linha); setas trocam de categoria; o contador e o atalho têm texto para leitor de tela; o diálogo passa no `axe` sem violação séria, fechado e com os recolhidos abertos (componente e E2E). |

---

## 7. Regras que valem para o app inteiro

1. **A pasta do pack só recebe conteúdo do pack.** Nenhum `.bak`, temporário, cache, log, jar auxiliar ou configuração do app. Gravações usam arquivo temporário com sufixo `.warden-tmp` na mesma pasta seguido de renomeação; esse sufixo está no `.packwizignore` e as sobras dele são apagadas ao importar a pasta e ao salvar uma config (só na pasta dela), menos as que podem ser a única cópia de um arquivo (ARCHITECTURE §6.5).
2. **Confirmação e reversão.** Ação que apaga ou substitui conteúdo do pack pede confirmação nomeando o que será afetado, e cria ponto de segurança nos casos listados em ARCHITECTURE §11.
3. **Erros explicados.** Toda mensagem de erro diz o que aconteceu e o que fazer, em pt-BR, com **Detalhes técnicos** recolhível (código do erro e saída da ferramenta) e **Copiar**.
4. **Sem internet.** Tudo o que não depende de rede continua funcionando. O que depende mostra "Sem conexão com a internet" e **Tentar de novo**; nunca fica carregando para sempre (limite de tempo em toda requisição).
5. **Nada de botão morto.** Toda ação visível funciona ou está desabilitada com dica explicando por quê.
6. **Teclado e acessibilidade.** Toda ação acessível por teclado, foco visível, contraste AA, textos alternativos em ícones com função.
7. **Uma janela.** Só uma cópia do Warden aberta por vez; abrir de novo foca a janela existente.
8. **Privacidade.** Nada é enviado a terceiros além das chamadas necessárias às APIs (Mojang, Modrinth, CurseForge, Adoptium, Maven dos loaders, GitHub e, com o consentimento da conversa, Gemini e a busca de issues no GitHub). Sem telemetria. O **Relatar problema** (UI-02, UI-03) só abre no navegador a issue já preenchida e redigida, que o próprio dono envia; o print da janela (UI-03) só vai para a área de transferência do computador, e quem decide colar na issue é o dono, vendo a imagem. O Warden nunca faz upload de perfis do spark nem de logs para serviços de colagem. (1.2) A checagem de segurança envia só hashes de arquivos ao Modrinth e à CurseForge, nunca o arquivo; a análise do travamento de um jogador só **baixa** o log do link que você colou (mclo.gs e os outros da T30), pelo Rust; as métricas de desempenho nunca saem do computador.
9. **Linguagem.** Português do Brasil, "você", frases curtas, sem gírias técnicas não explicadas (QUALITY §8).
10. **O pesado só sob demanda.** Servidor local, busca do culpado e perfil de desempenho só rodam quando o usuário pede, sempre com pausar ou cancelar e com uma explicação do que está acontecendo. O ▶ Testar continua fazendo só o teste normal (decisão D18).
11. **Tudo que roda em rede local fica em 127.0.0.1.** Servidor local, servidor de arquivos do teste "como o jogador recebe" e chamadas ao servidor web do KubeJS nunca escutam nem chamam fora do próprio computador.

## 8. Requisitos não funcionais

| Requisito | Meta |
|---|---|
| Abrir o app até a Lista de packs | < 3 s em máquina de referência (Windows 11, SSD, 16 GB). |
| Abrir um pack de 300 mods (com cache) | < 1 s até a lista visível. |
| Busca (Modrinth) | < 2 s em conexão comum; resultados parciais nunca travam a interface. |
| Atualizar índice (300 mods + 500 configs) | < 5 s. |
| Diagnóstico pré-teste (300 mods, cache quente) | < 3 s. |
| Raio-x de mixins e índices de pacotes (300 mods) | < 3 s sem cache; < 300 ms com cache por hash dos jars. |
| Busca em todas as configs (500 arquivos) | Índice pronto em < 2 s ao abrir o pack; cada busca em < 200 ms. |
| Início da página de descoberta | < 2 s em conexão comum, com no máximo 3 requisições por fonte. |
| Amostragem de desempenho durante o teste | A cada 1 s, sem custo perceptível no jogo (< 1% de CPU do Warden). |
| Console agrupado | Agrupa 50.000 linhas sem travar a interface. |
| (1.2) Segurança dos mods (300 mods, jars no cache) | Primeira verificação < 20 s sem contar a rede; seguintes < 2 s (cache por hash). |
| (1.2) Manutenção dos mods | No máximo 3 requisições ao Modrinth e 2 à CurseForge para 300 mods. |
| (1.2) Travamento de um jogador | Log de 25.000 linhas lido, redigido e comparado com 20 versões salvas em < 5 s (jars no cache). |
| Interface | Nunca congela; trabalho pesado sempre fora da thread da interface. |
| Memória do app (sem jogo) | < 500 MB. |
| Robustez | Encerrar o app à força em qualquer momento não corrompe o pack (gravações atômicas, testes de falha). |
| Registros | Arquivos diários, guardados por 14 dias, sem chaves nem tokens. |

## 9. Fora da v1

Revisado na tarefa D5: as seis funções do Warden 1.2 "Profissional" (T28 a T33) **não fazem parte da v1**; são uma versão posterior, a 1.2 (§4, marco M6; numeração da ADR-0071). Continuam fora da v1 e da 1.2 o assistente de migração de versão do Minecraft (P2), publicar no Modrinth e na CurseForge e o editor de quests. Itens novos que nasceram da 1.2 e ficaram para depois estão marcados "(D5)" abaixo.

Revisado na tarefa D4 (decisão D15): saíram desta lista o teste com servidor dedicado (agora T27, P1), "entrar direto no mundo" (Quick Play, agora nos perfis do teste, T11), importar `.mrpack` e zip da CurseForge (agora T24, P1) e os kits de performance (agora P1, T03 e T08).

- Quilt; Legacy Fabric para 1.7.10/1.12.2 (pode vir depois); versões anteriores a 1.7.10 além do "melhor esforço"; snapshots do Minecraft.
- Login Microsoft/Mojang, contas, skins personalizadas (o jogo offline usa a skin padrão do Steve, ADR-0350), multiplayer online.
- Teste com um mundo antigo trazido de fora (P2).
- Publicar direto no Modrinth/CurseForge (upload pela API).
- Várias variantes do mesmo pack (versões do Minecraft diferentes no mesmo projeto) e assistente de migração de versão do Minecraft (P2).
- Editor de `servers.dat`, formulário para YAML, detecção de conflitos de teclas, modelos de pack ("Salvar como modelo", "Criar a partir de um modpack"), datapacks globais e datapacks como Tipo na página de descoberta (todos P2).
- Diagnóstico avançado P2 (R5A §10.1): raio-x de mixins com tradução de nomes sem refmap e aplicação a seco do Mixin; perfil automático do cliente (JFR ou agente do spark) e tempo por mod no Fabric; busca do culpado em configs, scripts ou por desempenho; saída estruturada do log4j por faixa.
- Edição avançada P2 (R5B §9): padrões de config gerados por servidor ou por cliente limpo ("Descobrir padrões"); metadados de config lidos do bytecode e dicionário curado de configs populares; autocompletar completo de KubeJS com `tsc` e ProbeJS e servidor de linguagem de ZenScript; matriz de perfis ("qual a memória mínima?"); "Ver como este modpack configurou o mod X"; importar perfil do app do Modrinth.
- Painel git completo (branches, merges), trazer mudanças do GitHub (P2), sincronização entre computadores além do GitHub.
- Atualização automática do Warden; atualização remota dos dados curados (conflitos, kits, categorias); macOS; empacotamento oficial para Linux (o app compila e roda em Linux para desenvolvimento).
- Temas além do Deep Dark; outros idiomas.
- Editor de quests (FTB Quests, Better Questing e afins).
- (D5) Atualização remota da lista de sinais de segurança (como os demais dados curados); procurar rastros de malware no computador (pastas e serviços deixados pelo fractureiser e afins); enviar arquivos a serviços de análise de terceiros (VirusTotal e afins); regras YARA.
- (D5) Configurar o unificador de itens sozinho (escrever a config do AlmostUnified com a prioridade dos mods); unificação de líquidos.
- (D5) Comparar desempenho entre computadores diferentes; desempenho medido automaticamente em cada teste com o spark.
- (D5) Receber travamentos dos jogadores automaticamente (sem colar link nem arquivo).
- (D7, decisão D36) Pedir à CurseForge a chave oficial "de aplicativo" e fazer um fork do packwiz-installer que mande essa chave nos downloads. Ficam em segundo plano: a exigência de chave nos downloads da CDN da CurseForge foi anunciada mas ainda não vale (R7 §8.3, risco R1), o Warden é de uso pessoal, e manter um fork de um projeto parado desde 2024 é trabalho contínuo. O aviso ao publicar (T18), a preferência pelo Modrinth na busca e a instância pronta para o Prism cobrem o caso comum; o assunto volta se o "Testar como o jogador recebe" começar a falhar nos mods da CurseForge (ADR-0051).

## 10. Decisões do dono

Respondidas pelo dono em 01/10/2026. O dono aceitou as recomendações, com exceção de D1. D10 a D14 vieram da revisão da estrutura (tarefa D2), no mesmo dia; D14 alterou D2. D15 a D26 vieram das pesquisas R5A e R5B (tarefa D4), também no mesmo dia. D27 a D32 são as seis funções que o dono aprovou em 02/10/2026, ao perguntar o que faltava para o Warden ser um gerenciador de mods profissional; D33 é a decisão do orquestrador de entregá-las como uma versão nova do app (tarefa D5). D34 a D37 são decisões do dono de 04/10/2026 sobre a pesquisa R7 e a cópia do packwiz, aplicadas na tarefa D7. D38 e D39 vieram do primeiro relato do dono com o app em uso (issue #1), em 13/10/2026, aplicadas na tarefa RELATO-1. D41 é o pedido do dono de 26/12/2026 sobre o cartão Saúde do pack. D42 é o pedido do dono do mesmo dia sobre o menu do pack. Os detalhes de cada uma foram definidos na D5 a partir de pesquisa e estão nas telas e ADRs citadas.

| # | Pergunta | Decisão |
|---|---|---|
| D1 | Exportar já na v1 também em `.mrpack` (Modrinth) e zip da CurseForge? | **Sim, na v1** (P1; T19, tarefa E-02 do ROADMAP). |
| D2 | Cada pack com repositório próprio no GitHub? | ~~Sim, um repositório privado por pack.~~ **Alterada pelo dono em 01/10/2026:** um repositório por pack, **público recomendado**, porque o GitHub passa a distribuir o pack aos jogadores pelo link do `pack.toml`; privado fica como opção "só backup, sem atualização automática para jogadores" (T18, ADR-0028). |
| D3 | Permissão para publicar no GitHub? | **Token** colado no app (guardado como as demais chaves, T21) na v1; login pelo navegador depois. |
| D4 | Como instalar no Windows? | **Instalador .exe comum sem assinatura digital.** |
| D5 | Aceitar a licença do kit da Microsoft usado pelo `cargo-xwin` para gerar a versão de Windows no WSL? | ~~**Sim** (resposta explícita do dono em 01/10/2026).~~ **Sem efeito desde a ADR-0048 (04/10/2026):** o desenvolvimento passou para o Windows nativo e o `cargo-xwin` saiu do plano. |
| D6 | Mundos dos testes persistem entre testes? | **Sim**, na instância de teste do pack (nunca no pack), com botão para apagar. |
| D7 | Oferecer limpeza ao abrir pack dos apps antigos? | **Sim**, mostrando a lista antes e criando ponto de segurança; nada é apagado sem confirmação. |
| D8 | Só versões estáveis por padrão? | **Sim**, com opção em Configurações para incluir beta/alpha. |
| D9 | Quando rodar a CI de Windows? | **Check, cofre e instalador ao integrar na `main`; E2E e conformidade à noite, só quando há código novo na `main`; tudo, inclusive desempenho, antes de publicar uma versão.** Linux em toda mudança; testes de rede e avisos de segurança uma vez por semana. Mudada pelo dono em 22/12/2026 (ADR-0075); antes era "ao integrar na `main` e uma vez por noite". |
| D10 | Estrutura de navegação (tarefa D2)? | **Alternativa A**: dois níveis (app e pack), 6 seções no pack (Mods, Configs, Problemas, ✦ Diagnóstico com IA, Histórico, Exportar), Testar no cabeçalho; mudanças M1–M12 da `docs/design/ESTRUTURA.md` aplicadas (§5, ADR-0026). |
| D11 | Buscar mods por fonte separada ou junto? | **Busca combinada** Modrinth + CurseForge, com a fonte marcada e sem duplicatas; sem chave da CurseForge, só Modrinth com aviso (T08, ADR-0027). |
| D12 | Onde guardar as chaves? | **Sempre no cofre do Windows** (decisão revista no relatório de bugs nº 1, P12): sai a opção do arquivo `.env`, e quem a usava tem as chaves levadas para o cofre (T21, ADR-0069, que substitui a ADR-0025). |
| D13 | Qual Java usar? | **O mais novo que funciona** com cada versão, sempre atualizado, com o motivo à vista quando não for o mais novo (T11, T21, ADR-0029). |
| D14 | Para que serve o GitHub? | **Distribuir o pack aos jogadores:** salvar é local; versões marcadas como finais são publicadas, com changelog e Release; jogadores atualizam pelo link do `pack.toml` (T16–T18, ADR-0028). Substitui o "sempre privado" da D2. |
| D15 | O app está "simplificado demais": o que entra das funções avançadas? | **Entram na v1**, com as prioridades P0/P1 das seções "Implicações para o Warden" da R5A (§10.1) e da R5B (§9): busca do culpado (T25); IA "médico" com ferramentas e conversas por pack (T14); raio-x de mixins, camadas A e B, só avisos (T07, T14); grafo de dependências e nota de saúde (T06, T14, T02); console agrupado por mod, memória ao vivo e tempo de carregamento (T13); spark e perfil de desempenho (T13); histórico de travamentos (T14); configs com formulário, busca em todas as configs e restaurar padrão (T12); editor de scripts KubeJS/CraftTweaker no escopo v1 da R5B (T26); perfis do teste com Quick Play (T11); "Testar como o jogador recebe" pelo link (T13); **importar** `.mrpack`, zip da CurseForge e instância do Prism (sobe para P1, T24); pacote para servidor (T19); **kits de desempenho** (sobem para P1, T03, T08); **página de descoberta** em tela cheia aberta por Adicionar, com populares, categorias, seleção múltipla, busca combinada e navegar por modpacks com "Adicionar N selecionados" (T08). |
| D16 | Mods padrão em pack novo? | **spark e Crash Assistant**, marcados no assistente e desmarcáveis, com o envio de dados ao autor do Crash Assistant desligado na config inicial. O Crash Assistant fica **fora dos testes normais** e **dentro do "Testar como o jogador recebe"**. O Warden só inclui o mod no pack e nunca usa o código dele (cláusula de não concorrência da licença; T03, T13, ADR-0033). |
| D17 | Como a IA pede permissão? | **Uma vez por conversa**, mostrando o que a IA poderá consultar; cada envio fica visível no chat; nada muda no pack sem clicar em **Aplicar**. A IA pode procurar problemas parecidos nas issues do GitHub dos mods, enviando o nome do mod e palavras do erro, nunca o log (T14, ADR-0030; substitui em parte a ADR-0014). |
| D18 | Servidor local? | **Ferramenta opcional e sob demanda**, nunca parte do ▶ Testar normal. Usos: "Testar como servidor" (menu ▾), validar o pacote para servidor e apoio à busca do culpado quando necessário (o Warden explica e pede antes de abrir). Escuta só em 127.0.0.1, fecha sozinho ao terminar e avisa se a RAM livre for insuficiente (T27, ADR-0032). |
| D19 | EULA da Mojang para o servidor local? | **Pedida uma vez, com o link, e lembrada**; dá para revogar em Configurações (T21, T27). |
| D20 | Nomes? | A seção Configs passa a ter a descrição **"Arquivos de ajuste e scripts do pack"**; **"Abrir pack existente" vira "Abrir ou importar…"** (T02, T04, T05, ESTRUTURA §13). |
| D21 | Higiene e segredos dos arquivos novos? | Acrescentar ao `.packwizignore` padrão e aos "sempre ignorados" da captura: `/kubejs/config/web_server.json`, `/.probe/`, `/.vscode/`, `/local/kubejs/`, `config/spark/*.sparkprofile`, `config/spark/*.sparkheap`, `config/spark/tmp*` (T04, T15, ARCHITECTURE §6.4 e §8.4). |
| D22 | Pacote para servidor? | **Duas variantes:** padrão = baixa os mods pelo link do pack (bootstrap com `-s server`); alternativa = zip com os mods dentro (T19, ADR-0035). |
| D23 | Busca do culpado demorada? | Pode levar **20 a 40 minutos** num pack grande, sempre com **pausar e cancelar** e explicação clara do que está fazendo (T25, ADR-0031). |
| D24 | Onde mostrar a nota de saúde? | Em **Problemas** e também na lista **Meus packs** (T02, T14). |
| D25 | Achados fora do escopo das pesquisas? | **Aplicar:** linha de ajuda sobre o erro 403 do bootstrap no passo a passo dos jogadores (T18); aviso de que o NeoForge apaga chaves desconhecidas e volta valores fora da faixa ao padrão (T12); `env: "unknown"` aceito na leitura de `.mrpack` e nunca gerado (T19, T24); correções de documentos da R5A §10.3 (ARCHITECTURE §7.4, §8.4, §9.5; ADR-0014; R2 §6.4). |
| D26 | Spikes recomendados? | **Entram no ROADMAP** como tarefas antes das que dependem deles: S-R5-1 (intermed), S-R5-2 (memória pelo `hsperfdata`), S-R5-3 (marcadores da busca do culpado), S-R5-4 (laço de ferramentas do Gemini). |
| D27 | Checar a segurança dos mods (malware)? | **Sim.** Conferir o hash de cada jar com o arquivo oficial do Modrinth e da CurseForge e procurar sinais conhecidos, com atenção especial a arquivos do computador, links diretos e packs importados; obrigatória antes de publicar; resultados em Problemas; a interface diz que não é um antivírus; nenhum arquivo é enviado a terceiros (só hashes). A lista de sinais vem com o Warden e é atualizada a cada versão do app (recomendação do orquestrador; baixá-la de um repositório fixo fica como ponto pendente para o dono) (T28, ADR-0040, ADR-0041). |
| D28 | Vigiar mods removidos ou abandonados? | **Sim.** Ao abrir o pack (com limite de frequência) e sempre antes de publicar: projeto removido ou arquivado, arquivo removido, sem atualização há mais de 18 meses, sem versão para o Minecraft mais novo; substitutos da mesma plataforma com o motivo; respostas da CurseForge só em memória (T29, ADR-0042). |
| D29 | Analisar o travamento de um jogador? | **Sim.** Em Problemas, por link (mclo.gs e afins) ou arquivo; o Warden identifica a versão do pack do jogador, roda o mesmo diagnóstico e oferece a IA com as mesmas regras de consentimento; dados pessoais removidos (T30, ADR-0043). |
| D30 | Notas e grupos de mods? | **Sim.** Nota curta por mod e grupos do usuário, com filtro e agrupamento em Mods e a opção de usar as notas no resumo da versão; guardados em `.warden/mods.toml`, porque o packwiz apaga campos desconhecidos do `.pw.toml` (T31, ADR-0044). |
| D31 | Avisar sobre itens repetidos entre mods? | **Sim**, como **conselho**: detecção pelos jars (tags, nomes, geração de minério) e a solução da versão certa (AlmostUnified nas versões novas; UniDict em 1.7.10 e 1.12.2); categoria própria em Problemas que tira no máximo 3 pontos da saúde (T32, ADR-0046). |
| D32 | Acompanhar o desempenho entre versões? | **Sim.** Cada teste guarda tempo para abrir, memória máxima e, com spark, o tempo por tick; gráfico por versão salva no Histórico; aviso quando uma versão fica mais pesada, comparando só testes com o mesmo perfil no mesmo computador; dados só locais (T33, ADR-0047). |
| D33 | As seis funções entram na v1? | **Não: formam o Warden 1.2 "Profissional"** (chamado de 1.1 até a renumeração de 25/10/2026, ADR-0071), versão posterior à v1 (marco M6), com etiqueta "1.2" na SPEC. A v1 só deixa os ganchos prontos, sem aumentar o trabalho além do mínimo (ARCHITECTURE §21, ADR-0039). Decisão do orquestrador, dentro da aprovação do dono. |
| D34 | Gerar uma instância pronta para os jogadores? (R7, decisão 1) | **Sim, na v1** (P1): um arquivo que o jogador arrasta para o Prism Launcher, e o Prism baixa os mods, inclusive os da CurseForge, com a chave dele. Em Exportar e no resultado do Publicar versão, anexado à Release (T18, T19, ADR-0050, tarefa E-04). Decidida em 04/10/2026. |
| D35 | Avisar ao publicar sobre mods que só existem na CurseForge? (R7, decisão 4) | **Sim, na v1**, como aviso que não bloqueia, com a troca pelo Modrinth quando o mesmo mod existir lá; motivo: a CurseForge anunciou exigir chave nos downloads e o packwiz-installer dos jogadores não manda chave (R7 §8.3, risco R1) (T18, ADR-0051). Decidida em 04/10/2026. |
| D36 | Pedir a chave oficial "de aplicativo" à CurseForge e fazer fork do packwiz-installer? | **Em segundo plano, fora do escopo por enquanto** (§9, ADR-0051). Decidida em 04/10/2026. |
| D37 | Como tratar a cópia do packwiz? | **Cópia fixa + patches nossos** (ADR-0007); todo defeito do packwiz que o Warden achar vira patch documentado (ou contorno documentado) em `third_party/packwiz` (ADR-0049). Decidida em 04/10/2026. |
| D38 | O app em tela cheia (relato do dono, issue #1)? | **Pensado também para tela cheia** (o dono usa o Warden maximizado em 1920×1080): a coluna de conteúdo fica **centralizada**, com largura de leitura para formulários (Configurações), padrão para o resto e larga para listas e grades (Meus packs, Mods, Adicionar), com as ações do cabeçalho na mesma coluna; os estados vazios de página inteira (Meus packs sem packs, pack sem mods) ficam **no centro** da área; **Criar pack** (T03) e **Abrir pack** (T04) abrem como **diálogo** por cima de Meus packs, não como tela própria (HANDOFF §5, ESTRUTURA). Decidida em 13/10/2026. Meus packs passou a ocupar a janela toda em 25/12/2026 (ADR-0170). |
| D39 | Qual loader recomendar em Criar pack? (relato do dono, issue #1) | **O melhor para a versão, do melhor para o pior: NeoForge > Forge > Fabric > outros loaders > vanilla.** O primeiro que existe na versão ganha a etiqueta "Recomendado" e vem marcado; a "recomendada" do Forge só decide qual versão do Forge vem escolhida e aparece só em "Escolher outra versão" (T03, item 3; CA-T03-09). Decidida em 13/10/2026. |
| D40 | IA com mais de um provedor na 1.0? | **Sim: Gemini (padrão, tem plano gratuito), OpenAI e Claude (Anthropic)**, todos pela API oficial e com a chave do próprio usuário; nada de "compatível com OpenAI", agregador ou IA local nesta versão. Cada conversa fica no provedor em que começou (T14, T21; ADR-0060). Decidida em 18/10/2026. |
| D41 | Ignorar direto no cartão Saúde do pack o que tirou pontos? (pedido do dono) | **Sim, e a nota sobe na hora**: botão **Ignorar** em cada aviso sobre os mods, inclusive "sem versão nova há N meses", que antes não dava para ignorar; o ignorado continua à vista em "Ignorados por você", com **Voltar a contar**. Erros se ignoram só na lista de achados, e o resultado dos testes não se ignora (T14; ADR-0091). Decidida em 26/12/2026. |
| D42 | O menu do pack recolhe em alguma tela? (pedido do dono, 26/12/2026) | **Não: fica sempre aberto**, com ícone, nome e contador, em todas as telas do pack. E ganha a entrada **Loja de mods**, logo abaixo de Mods, que abre a página Adicionar ao pack; as seções continuam 6 (T05, T08, ADR-0201; muda a N6 da ESTRUTURA). Decidida em 26/12/2026. |
| D43 | Como tirar uma config do pack e colocar de volta, na seção Configs? | **Direto na árvore, por arquivo, por pasta e por grupo**, com **Trazer para o pack** e **Tirar do pack…**. O arquivo tirado continua no teste local (T12; ADR-0172; CA-T12-16). Pedida em 26/12/2026. |

### Decisões pendentes do dono

Recomendações das pesquisas e dos spikes que **ainda não foram decididas**. Nada abaixo muda o comportamento descrito nesta SPEC até o dono responder; quando ele responder, a decisão entra na tabela acima com número novo.

| Origem | Pergunta | Recomendação de quem pesquisou | Enquanto não houver decisão |
|---|---|---|---|
| R6 (`docs/research/07-seguranca-dos-mods.md` §8.3), decisão 1 | Pedir ao antivírus do computador (pela AMSI do Windows) para examinar os mods? | Sim, ligado por padrão, com opção de desligar. | A T28 (1.2) não usa o antivírus. |
| R6, decisão 2 | Consultar a "ficha" dos arquivos no VirusTotal (só o hash, só para mods de fora do Modrinth e da CurseForge, com a chave do usuário)? | Oferecer a opção, desligada por padrão. | Continua fora (§9, D5: serviços de análise de terceiros). |
| R6, decisão 3 | Quando o antivírus disser que um mod é perigoso, bloquear como um sinal conhecido? | Sim, bloquear (sem "Testar mesmo assim"; publicação bloqueada salvo "Confiar neste arquivo"). | Sem efeito enquanto a decisão 1 não for tomada. |
| R7 (`docs/research/08-concorrencia-e-mercado.md` §8.4), decisão 2 | Lista de mods para os jogadores (nome, versão, link), publicada com o pack e em Exportar? | Sim, na 1.2. | Não planejada. |
| R7, decisão 3 | Na página de manutenção, escolher outra versão do Minecraft e ver quantos mods já existem para ela? | Sim, na 1.2, como extensão da T29; o assistente de migração continua P2. | Não planejada. |
| R7, decisão 5 | Publicar direto no Modrinth e na CurseForge continua fora? | Continuar fora. | Continua fora (§9). |
| S-R5-1 (`docs/spikes/S-R5-1-intermed.md` §9 item 2) | Mostrar em Problemas (`W_MIXIN_OVERLAP`) só as sobreposições de mixins de risco alto, deixando as médias no raio-x do mod e na IA, sem tirar ponto da saúde? Nos 3 packs do spike, isso dá 2 avisos reais em vez de 74. | Sim. | Vale "alto ou médio" (T14, ARCHITECTURE §9.6); a D-10 deixa a gravidade mínima num dado. |
| Ponto pendente da decisão D27 | Baixar a lista de sinais de segurança de um repositório fixo, em vez de só atualizá-la com o app? | Atualizar com o app (como está). | Atualizada a cada versão do app (ADR-0041). |
| S-R5-3 §8 (informação para o dono, ligada à D23) | A estimativa medida da busca do culpado passa dos 20 a 40 minutos da D23 em packs grandes: cerca de 1 hora para uma dupla num pack de 300 mods que leva 2 min 30 s para entrar no mundo. Manter a busca assim? | Manter, mostrando o tempo real no diálogo (T25) e com pausar e continuar outro dia. | A T25 mostra a estimativa medida, sem esconder quando passa de 40 minutos. |

## 11. Rastreabilidade

| Tela | Tarefas do ROADMAP |
|---|---|
| T01, T21 | P1-13 (cofre ou `.env`: F0-05; Java em Configurações: L-01; IA: D-04; vários provedores de IA: D-15 a D-18; Armazenamento: A-06; Sobre o Warden: F0-06; EULA: L-09) |
| T02, T03, T04 | P1-07 (inclui Apagar pack, P1); coluna Saúde: D-08; Mods iniciais e kits: P1-18; higiene dos arquivos novos: P1-01 |
| T05, T06, T07 | P1-08 (layout do app sem barra lateral e rodapé de Tarefas: F0-06; recarga automática por mudança externa: A-05; trocar versão e dependências órfãs: P1-15); consultas do grafo e "Por que está no pack": D-07; Grafo: D-11; raio-x de mixins: D-10 |
| T08, T09 | P1-09 (página em tela cheia, seleção múltipla e motor da busca combinada com o Modrinth), P1-10 (CurseForge na busca combinada e link), P1-11 (link direto e arquivo), P1-16 (início, categorias e pré-visualização completa), P1-17 (navegar por modpacks), P1-18 (kits na página de descoberta) |
| T10 | P1-12 |
| T11 | P1-08 (Informações do pack), L-04 (Ajustes do teste), L-01 (Java automático e motivo), P1-14 (opcionais, fixar), P1-15 (trocar versão do loader), L-08 (perfis e Quick Play) |
| T12 | C-01, C-02, C-04 (formulário em camadas), C-05 (busca em todas as configs), C-06 (padrões, restaurar e validação de faixa) |
| T13 | L-01, L-02, L-03, L-04, L-05, L-07 (como o jogador recebe), L-08 (perfis), L-10 (RAM e tempo de carregamento), L-11 (memória da JVM), L-12 (perfil de desempenho), D-09 (console agrupado), P1-18 (ferramentas do jogador) |
| T14 | D-01, D-02, D-03, D-04 (IA com ferramentas e conversas), D-05 (índices), D-06 (assinatura e travamentos), D-08 (saúde do pack), D-10 (aviso de mixin), C-06 (aviso de faixa e de config resetada), D-14 (propostas e consultas externas da IA), D-15 a D-18 (IA com vários provedores) |
| T15 | C-03 |
| T16, T17 | V-01, V-02 |
| T18 | V-03 (com E-01 para o conteúdo publicado, D-01 e L-04 para os avisos; aviso de mods só da CurseForge), E-04 (instância pronta para o Prism no resultado) |
| T19 | E-01, E-02, E-03 (pacote para servidor), E-04 (instância pronta para o Prism) |
| T20 | L-06 |
| T22 | F0-05, F0-06 |
| T23 | F0-06 (aviso legal e versão), P1-13 (como seção de Configurações), A-02 (licenças de terceiros) |
| T24 | P1-19 |
| T25 | D-12 (no cliente e modo assistido), D-13 (com o servidor local) |
| T26 | C-07 |
| T27 | L-09 |
| T28 (1.2) | W-01 (sinais e leitura dos jars), W-02 (conferência com o oficial, página, Testar, adicionar e importar), W-03 (checagens obrigatórias do Publicar) |
| T29 (1.2) | W-04 (manutenção), W-05 (substitutos) |
| T30 (1.2) | W-06 (leitura do log e versão do jogador), W-07 (página, Travamentos e IA) |
| T31 (1.2) | W-08 |
| T32 (1.2) | W-09 |
| T33 (1.2) | W-10 |
| T06, T07, T14, T16, T17, T18 (partes 1.2) | W-02, W-05, W-07, W-08, W-09, W-10 (cada uma registra o seu bloco); W-11 (saúde do pack com as categorias novas e painel Verificações do pack); W-12 (revisão e fluxos de ponta a ponta da 1.2) |
| Relatar problema | UI-02, UI-03 (redesenho do diálogo e print da janela) |
