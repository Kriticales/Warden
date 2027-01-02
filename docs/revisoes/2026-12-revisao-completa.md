# Revisão completa de dezembro de 2026

Registro para quem vai continuar o projeto, atualizado para a 1.1.5 em 28/12/2026, com os itens 41 a 43 da §4.3 acrescentados na 1.1.6, em 02/01/2027. O que mais interessa está na §4 (o que ficou de fora), na §5 (sobras do que entrou) e na §6 (testes instáveis). **Os consertos que faltam estão descritos um por um em [`2026-12-pendentes/`](2026-12-pendentes/README.md).**

Os registros de trabalho (achados completos, relatório de cada pacote, capturas) ficaram só na VPS do dono. Por isso cada item daqui traz o que é preciso para começar sem eles: o defeito, onde fica, o conserto pensado e as armadilhas. Os ids como `pb-24` são os dos achados da revisão.

Os defeitos das §§4 e 5 foram conferidos **lendo** o código em `755e71b9`, o commit que fechou o conjunto da 1.1.4. Os itens 22 a 40 da §4.3, que vieram das revisões da 1.1.5, foram conferidos em `2ef87889` e em `cb0374f5`; os itens 41 a 43, das revisões da 1.1.6, em `f9001ada`. Nada foi reproduzido rodando o app nesta conferência; onde alguém executou, o item diz. O que não se vê no código (limites aceitos, o que ninguém mediu) vem dos relatórios dos pacotes.

Os arquivos de `2026-12-pendentes/` citam linhas deste registro como ele era na 1.1.3: `git show 5037aa18:docs/revisoes/2026-12-revisao-completa.md`.

Caminhos abreviados: `src-tauri/`, `commands/`, `test_hooks/` e `lock_rule_tests/` ficam em `apps/desktop/src-tauri/src/`; `e2e/`, em `apps/desktop/`; `lib/` e `features/`, em `apps/desktop/src/`; os arquivos de texto da interface (`saude.ts` e outros), em `apps/desktop/src/i18n/pt-BR/`.

## 1. O pedido e o método

Em 24/12/2026 o dono pediu uma revisão de todo o código, para melhorar o desempenho e diminuir os bugs. Ela partiu do commit `8cfec213` (a 1.1.1 mais a ADR-0077 e o README novo).

1. **Leitura** de todo o código por área (crates, comandos do app, telas, testes, CI), com revisores independentes e um verificador que tentava derrubar cada achado.
2. **Pacotes:** os achados confirmados foram agrupados por arquivo e assunto.
3. **Conserto:** cada pacote teve a sua branch (`fix/rev12-p-<pacote>`), teste que falha antes, revisão adversarial por outro agente e CI. Só depois entrou num tronco (`fix/rev12-revisao-completa`), um pacote por vez.
4. **CI completa** (Linux e Windows) do tronco nos pontos de entrega.
5. **Antes de cada versão**, uma revisão do conjunto por área e as notas conferidas duas vezes contra o código.

Depois da 1.1.3, o mesmo processo seguiu com o que tinha ficado anotado: os 13 pacotes de fora, as sobras, os defeitos conhecidos das notas, os testes instáveis e um pedido do dono que não tinha entrado inteiro (a imagem dos mods). O levantamento, por leitura, deu 93 pacotes novos.

## 2. Os números

| O quê | Quantos |
|---|---|
| Problemas distintos da primeira leitura | 321: 2 críticos, 34 altos, 141 médios e 144 leves |
| Registros que vieram depois, até a 1.1.3 | 117: 76 das revisões do conjunto antes da 1.1.2, 10 de outras duas revisões do conjunto, 11 do desenho novo das telas, 8 de defeitos mostrados pela CI, 9 dos pedidos do dono de 26/12, 2 da revisão do conjunto antes da 1.1.3 e 1 da revisão só da diferença |
| Registros do levantamento depois da 1.1.3 | 245, nenhum crítico |
| Pacotes criados | 289: 196 até a 1.1.3 e 93 depois dela |
| Pacotes que entraram inteiros | 235: 110 na 1.1.2, 73 na 1.1.3, 32 na 1.1.4 e **20 na 1.1.5** |
| Pacotes que faltam | **54**, com 170 achados: 24 de gravidade média e 146 de baixa (§4). Um deles, o `historico-tela`, entrou quase todo na 1.1.5 e só espera uma tela |

Os 2 críticos e os 34 altos da primeira leitura entraram até a 1.1.3, e os 8 pedidos que o dono fez em 26/12 também.

**Os 32 da 1.1.4**, pela gravidade mais alta de cada um: 14 altos, 13 médios e 5 leves. Dez vêm dos 13 que tinham ficado de fora da 1.1.3, e 22, do levantamento. Dos 74 que ficaram, 3 eram daqueles 13 (`curseforge-chave-e-cliente`, `xtask-ci-e-instalador` e `ci-publicar-em-repositorio-privado`), e 71, do levantamento.

**Os 21 da 1.1.5:** 13 médios e 8 leves, com 48 achados fechados (16 médios e 32 leves). Entrou também um conserto que não tinha pacote, a conferência das notas de publicação (ADR-0348): ao todo, 22.

**A revisão do conjunto antes da 1.1.4** foi só por leitura, em quatro passadas, porque o tronco andava enquanto ela rodava. Cada achado passou por um verificador que tentava derrubá-lo.

- **Primeira e segunda:** nenhum impedimento. A primeira confirmou que o conserto da senha na linha de baixo (`pa-13`, alto) valia para os logs, mas não para as configs que o Sculk lê. Daí saiu o pacote `ia-senha-na-linha-de-baixo-ao-ler-config`.
- **Terceira: um impedimento**, criado por esse pacote (`x5-4`). Com a config redigida inteira, uma regra que passa da quebra de linha tomava o nome da chave de baixo pelo valor, e a senha de verdade ia à vista. Foi consertado antes de a versão sair (`ia-config-inteira-sem-mostrar-mais-que-a-linha`) e nunca foi publicado.
- **Quarta:** nenhum impedimento e nenhum achado novo.

Os defeitos que essas passadas acharam e que não foram consertados estão na §4.3.

## 3. O que entrou

As notas dizem, em linguagem de quem usa, o que mudou: [1.1.2](../versoes/1.1.2.md), [1.1.3](../versoes/1.1.3.md), [1.1.4](../versoes/1.1.4.md) e [1.1.5](../versoes/1.1.5.md).

### Na 1.1.2 e na 1.1.3

- **Perda de dados:** Limpar, Remover, trazer configs, recriar a instância e o texto não salvo de Configs. Eram daqui os dois críticos: o Limpar que apagava sem volta e o "Trazer configs" que podia gravar o contrário do que a tela dizia. Fechar o Warden espera a gravação em curso.
- **A trava do pack:** nenhuma operação a segura enquanto usa a rede ([ADR-0078](../decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md)). A tabela em `apps/desktop/src-tauri/src/lock_rule_tests/` tem uma linha por comando, ferramenta da IA, tipo de proposta, modo do Testar e objetivo da busca do culpado, e não aceita mais pendência. Cerca de 40 provas dela são por leitura do código, não por teste, com o motivo na linha.
- **Diagnóstico:** menos alarmes falsos, tolerância de versão dos loaders, Sinytra Connector, "Por que travou" e a limpeza de dados pessoais antes da IA. Uma verificação rápida não apaga mais o que a completa achou, e cada dependência que falta se ignora separadamente. Por isso o identificador de dois avisos mudou (dependência que falta e mod recomendado ausente): os que já estavam ignorados voltam a aparecer uma vez.
- **Testar, servidor local e launcher:** prazos na instalação, arquivos pela metade, processos órfãos, Crash Assistant e atualização do Java.
- **Sensor Sculk:** limite de tokens por pergunta, troca de modelo quando o mais forte não atende e propostas com o canal certo.
- **Packs, mods e exportação:** importação, atualizações, versões, publicação e pacote para servidor. **Localizar…** aceita também a pasta movida que não tinha o identificador do Warden.
- **Configs:** a busca e o filtro "Mudou do padrão" não cancelam mais um ao outro, e gravar uma config no pack deixou de provocar uma releitura extra do pack inteiro. Marcar uma config do pack como pessoal e desfazer antes do teste seguinte não faz mais esse teste apagá-la (`configs-pessoal-desfazer-sem-perder`): em `commands/configs_places.rs`, `take_out_of_pack` tira do manifesto da instância o que sai do pack, e o devolve se a retirada falhar; `unmark_personal` também tira o que o pack já não entrega, para quem marcou na 1.1.2 e ainda não testou.
- **Telas:** o desenho novo em Meus packs, Mods, Remover, Adicionar, Configs, Testar, Sensor Sculk e Configurações (1.1.2) e em Exportar (1.1.3). O protótipo que o dono mandou serviu de inspiração e não está no repositório. **Problemas e Histórico continuam com o desenho anterior.**
- **Pedidos do dono de 26/12:** entre eles, o menu do pack sempre aberto com a Loja de mods, o Ignorar no cartão Saúde (que agora mostra 5 motivos por categoria e **Mostrar mais**), a imagem dos mods na lista, as barras de rolagem e o menu da árvore de Configs, com **Trazer para o pack** e **Tirar do pack…** por arquivo e por pasta.

### Na 1.1.4

- **Dados:** o `options.txt` cortado não vira mais a cópia guardada; a config desmarcada como pessoal na 1.1.2 fica no primeiro teste; tirar do pack uma config pessoal manda para a Lixeira a versão do pack que nenhuma versão salva guarda; a limpeza de temporários não apaga mais um arquivo grande que não voltou ao lugar (`.warden-delete-*.warden-tmp`); um arquivo preso no fim do teste não derruba mais a lista do que mudou; **Marcar como pessoal** só aparece onde dá para desfazer. Apagar pack, Remover um item e Limpar dizem que a Lixeira pode não receber o arquivo: só o texto mudou (§4.3, item 1).
- **O app ao abrir:** com o `packs.json` estragado, abre com o que deu para ler e avisa; se não consegue abrir, mostra o motivo e o registra; apaga as cópias temporárias que sobraram (`startup_cleanup.rs`).
- **Privacidade:** nomes pessoais nos ids enviados à IA, senha com espaço ou na linha de baixo do nome, endereço escrito depois de "Forge " e perguntas antigas guardadas com o nome. O que ainda passa está nas §§4.3 e 5.
- **Busca do culpado:** cancelar vale desde o preparo; continuar avisa se o pack mudou na pausa; um mod já descartado não é religado; o fornecedor de uma biblioteca comum não escapa mais da busca; as gravações resistem ao antivírus.
- **Testar e scripts:** a primeira cópia do pack é mais rápida; um download estragado no cache se conserta na tentativa seguinte; **Recarregar no jogo** alcança o servidor local; **Apagar mundos** inclui o mundo do servidor.
- **Exportar, publicar e pacote para servidor:** packs com `no-internal-hashes`, menos memória, antivírus na gravação final, mundo do servidor que não é trocado, chave ilegível que para a publicação e o envio que o GitHub já tinha recebido.
- **Diagnóstico e telas:** um aviso ignorado que vira erro volta a contar; imagem dos mods no Grafo e na revisão das atualizações; a lista de Mods não volta sozinha ao rolar para longe; a higiene e a prévia de um pack não param mais a janela.
- **Só testes e CI:** as 10 portas seguidas do KubeJS, o lint do Windows, a medida da rolagem com imagem e os oito pedidos da CI (§7).

Dois pacotes entraram com uma parte de fora: `raio-x-e-relatar-sem-espera` (sem o `app-diag-5`) e `packs-apagar-sem-prometer-lixeira` (sem a decisão do dono). As duas partes estão na §4.3.

**A trava do pack na 1.1.4.** Nenhum comando mudou o ponto em que a pega nem o ponto em que a solta. O que mudou foi o que roda com ela na mão, ou sem ela:

- **Captura:** as releituras de um arquivo preso rodam com a trava de leitura que o fim do teste já tinha, por no máximo 2 s ao todo (`READ_RETRY_LIMIT`, em `crates/warden-instance/src/capture.rs`).
- **Tirar do pack uma config pessoal** (`take_out_of_pack`, em `commands/configs_places.rs`): é o quarto ponto que chama a Lixeira com a trava de escrita (ADR-0078, item 7). Se a Lixeira recusa, o arquivo fica no pack.
- **Deixar de ser pessoal**, no arquivo que só a lista do pack mostra: o `packwiz refresh` roda com a trava de escrita (ADR-0171, nota).
- **Redação do que vai à IA:** lê do `pack.toml`, sem a trava, a versão do pack e a do loader (`with_pack_versions`; ADR-0078, linha 25 da tabela de leitores).
- **`read_config`** (`src-tauri/ai_tools/read.rs`): a redação do arquivo inteiro passou a rodar com a trava de leitura, fora da thread do runtime. Medido: 6 ms para 13 KB e 122 ms para 8 MB com muitas linhas (§4.3, item 11).

### Na 1.1.5

Feita em 27 e 28/12/2026, em seis grupos, cada um com uma revisão de outro agente e a CI completa (Linux e Windows). Começou como a primeira parte da 1.2; no mesmo dia o dono adiou a 1.2 e mandou publicar os consertos à parte.

- **Mundos e dados do jogo:** `saves/`, `screenshots/`, `logs/` e `crash-reports/` só entram no índice e no histórico se o pack já os distribuía ou se o `.gitignore` os libera com `!` (`crates/warden-versioning/src/worktree.rs` e `crates/warden-project/src/transaction.rs`; ADR-0335). **Muda um hábito:** apagar a regra `/saves/` já não basta para distribuir um mundo.
- **Chaves:** o Publicar confere as "Notas para os jogadores", e uma chave com `_` colado antes não passa mais, na publicação e na redação da IA (ADR-0348).
- **Fechamento:** fechar o app espera criar, importar e abrir pela primeira vez um pack (`write_new_pack` e `write_imported_pack`, em `commands/packs.rs`; ADR-0122, nota), e `cache/links` é limpo na abertura.
- **CurseForge:** um cliente HTTP só por app, a chave recusada que volta a valer no **Testar** e a imagem dos mods dela (`curseforge_icons`).
- **Sensor Sculk:** a conversa fica ocupada antes de ser lida; a pergunta de seguimento esconde o nome que só o log revela; **Aplicar** avisa beta, alfa e Lixeira. **O arquivo da conversa passou a guardar dado pessoal**, no campo `learnedNames` (`crates/warden-ai/src/conversation.rs`), que não vai a pedido nem à tela.
- **Diagnóstico:** a Forgified Fabric API com o Connector, o nome do mod recomendado, faixas como "1.8-1.12.x" e tetos de memória no raio-x (`crates/warden-mixin`).
- **Exportar, Histórico e telas:** o resultado da exportação reaparece ao voltar, o disco saiu das threads do Tokio, as notas digitadas não se perdem, a prévia de Publicar procura quatro mods por vez, e os acertos de Configs, console, Chaves e contas, Saúde e Travamentos.
- **Só teste:** a causa do "cria um pack Forge 1.20.1…" que reprovava sempre na VPS era o Vite transformando a tela do pack no meio da espera.

**A trava do pack na 1.1.5.** Dois comandos mudaram. `diagnostics_crash_get`, ao devolver um resultado já gravado que pede a Fabric API original num pack de Forge ou NeoForge, pega a trava de leitura para ler os itens e a solta antes de abrir os jars. `pack_watch_start` passou a pedir a trava de **escrita**, numa tarefa à parte, só quando uma volta de versão interrompida deixou uma pasta com o nome provisório a devolver (`recover_folder_names`, em `commands/watch.rs`); a regra dele em `lock_rule_tests` foi de `NoLock` para `NoNetwork`. **Salvar versão** pega a trava no mesmo ponto, mas pergunta de novo a pasta do pack depois da rede. Na exportação, o disco roda em `block_in_place`: a guarda só se solta quando ele termina.

### Decisões e ADRs da revisão

**Decisões do dono** (SPEC §10): D41 (ignorar pelo cartão Saúde), D42 (menu sempre aberto e Loja de mods) e D43 (pôr e tirar configs do pack direto na árvore). A 1.1.4 e a 1.1.5 não trouxeram decisão nova.

**ADRs novas:** cada frente recebeu uma faixa de números, por isso há lacunas.

| Assunto | ADRs |
|---|---|
| Trava, dados e fechamento | [0078](../decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md), [0081](../decisions/0081-limpeza-usa-a-lixeira.md), [0120](../decisions/0120-o-que-recriar-a-instancia-guarda.md), [0122](../decisions/0122-fechar-espera-a-gravacao.md), [0150](../decisions/0150-aviso-durante-a-primeira-leitura.md), [0171](../decisions/0171-configs-pessoais-antes-do-primeiro-teste.md), [0202](../decisions/0202-localizar-pasta-sem-identificador.md) |
| Diagnóstico e saúde | [0084](../decisions/0084-tolerancia-de-versao-do-loader.md), [0091](../decisions/0091-ignorar-pelo-cartao-da-saude.md) |
| Sensor Sculk | [0090](../decisions/0090-modelo-forte-que-nao-atende.md), [0100](../decisions/0100-teto-de-tokens-por-pergunta.md) |
| Launcher, Java e rede | [0110](../decisions/0110-instalacao-do-motor-com-prazo.md), [0121](../decisions/0121-java-se-atualiza-em-segundo-plano.md), [0130](../decisions/0130-projetos-vencidos-do-modrinth.md), [0140](../decisions/0140-download-do-motor-com-nome-provisorio.md), [0151](../decisions/0151-janela-do-crash-assistant-no-teste.md) |
| Telas | [0160](../decisions/0160-menu-e-cabecalho-enxutos.md), [0170](../decisions/0170-meus-packs-na-largura-toda.md), [0172](../decisions/0172-tirar-do-pack-pela-arvore-das-configs.md), [0180](../decisions/0180-tela-do-sensor-sculk-com-menu-aberto.md), [0200](../decisions/0200-tela-de-mods-numa-linha-e-compacta.md), [0201](../decisions/0201-menu-do-pack-sempre-aberto-e-loja-de-mods.md) |
| Consertos da 1.1.5 | [0335](../decisions/0335-mundos-e-dados-do-jogo-fora-da-versao.md), [0345](../decisions/0345-excecao-temporaria-do-aviso-do-zbus.md), [0348](../decisions/0348-conferencia-das-notas-para-os-jogadores.md) |
| CI (depois da 1.1.3) | [0190](../decisions/0190-cache-de-compilacao-so-da-main.md), [0191](../decisions/0191-ferramentas-do-cargo-prontas.md), [0198](../decisions/0198-e2e-do-linux-em-fatias.md) |

Até a 1.1.3 foram atualizadas as ADRs 0036, 0060, 0064 e 0067. Depois dela, a [0060](../decisions/0060-ia-com-varios-provedores.md) e a [0067](../decisions/0067-configs-pessoais-e-tres-origens.md) de novo, a [0076](../decisions/0076-compilacao-do-linux-na-vps.md), a 0078, a 0091, a 0120, a 0171 e a 0172. Na 1.1.5, a 0122.

## 4. O que ficou de fora

Em 26/12/2026, com os consertos em andamento, o dono mandou: "Termine os consertos atuais e façá a 1.1.4, depois disso, eu vou dar inicio a 1.2 e eu faço o restante dos consertos". Dez minutos depois, avisado de que oito pacotes de gravidade alta ficariam de fora, completou: "Termina esses 8 de alta gravidade". Os oito entraram, com um médio de que um deles dependia. Ficaram 74 pacotes, e a 1.1.5 levou 21 deles.

**Faltam 54 pacotes, nenhum de gravidade alta:** 18 médios e 36 leves. Cada um está em [`2026-12-pendentes/`](2026-12-pendentes/README.md), num arquivo próprio, com os defeitos, a prova, o plano, o teste que deve falhar antes, os riscos e a ordem. O índice da pasta traz também as perguntas que esperam o dono.

Antes de começar um deles, confira no código de agora se o defeito ainda existe. Os planos foram escritos sobre a 1.1.3, e a 1.1.4 e a 1.1.5 mexeram em vários dos mesmos arquivos. Um achado já não se confirmou numa releitura de 27/12: o `pb-9`, em `apagar-e-recriar-pack` (o arquivo do pacote diz por quê).

### 4.1 Os 54 pacotes, por assunto

- **Diagnóstico (6):** falta acusada de mod que está no pack, desligado ou vindo da outra loja; um mod em `.zip` que impede a verificação completa; a mesma falta em dois cartões; um relatório só para todos os modos; "Por que travou" que culpa um mod inocente. Pacotes: `diagnostico-dependencias-certas`, `diagnostico-desligado-ou-sem-loja`, `diagnostico-mod-em-zip`, `diagnostico-relatorio-por-modo`, `diag-dependencia-num-cartao-so`, `travou-causa-certa`.
- **Lojas e mods (7):** atualizações da versão antiga do Minecraft e pequenos erros ao adicionar. Pacotes: `atualizacoes-alvo-certo`, `trocar-versao-e-previa`, `adicionar-arquivo-e-loja`, `adicionar-tela`, `mods-iniciais-tudo-ou-nada`, `packwiz-copia-de-trabalho`, `ui-pasta-que-volta-e-grafo-atual`.
- **Packs, importação e janela (7):** apagar o pack com um teste em andamento, pasta do OneDrive tomada por atalho, cancelar a importação. Pacotes: `fechar-espera-a-janela`, `apagar-e-recriar-pack`, `abrir-e-criar-pack`, `remover-e-lixeira`, `importar-cancelar-e-nomes`, `importar-tela`, `moldura-e-avisos`.
- **Configs (3):** textos que se cobrem, a opção clicada e a comparação de agora. Pacotes: `configs-aparencia`, `configs-tela`, `configs-busca-e-marcas`.
- **Histórico, exportar e publicar (5):** memória nas exportações, o aviso de versão não testada, a marca de versão final que falha. Pacotes: `versoes-remover-sem-ler-tudo`, `historico-tela` (só o `pb-66`; espera uma tela), `export-sem-carregar-tudo-na-memoria`, `publicar-aviso-nao-testada`, `publicar-e-servidor-textos`.
- **Testar, launcher e Java (10):** o fim do teste que espera a trava sem prazo, Forge cortado no download, as chaves do ambiente que chegam ao jogo (só em desenvolvimento e testes), a tela que não percebe o jogo fechado. Pacotes: `fim-do-teste-sem-espera`, `forge-arquivos-inteiros`, `processos-sem-chaves`, `erros-sem-pasta-do-usuario`, `java-escolha-e-download`, `teste-minecraft-fora-da-tabela`, `teste-tela-jogo-fechado`, `tarefas-espera-do-outro-servidor`, `captura-descartar-diz-o-que-ficou`, `captura-diz-a-verdade`.
- **Sensor Sculk (3):** leitura cortada sem aviso à IA, respostas descartadas ou aceitas pela metade. Pacotes: `ia-leitura-completa`, `ia-motor-e-respostas`, `ia-modelo-aposentado`.
- **Testes, ferramentas e documentação (13):** `xtask-ci-e-instalador`, `ci-publicar-em-repositorio-privado`, `e2e-firmes`, `e2e-reabrir-espera-o-app-fechar`, `e2e-endereco-aberto-lido-inteiro`, `e2e-depois-dos-prs`, `culpado-testes-firmes`, `testes-rust-firmes`, `launcher-teste-do-processor-lento`, `rust-formatacao`, `docs-arquitetura`, `docs-desempenho`, `docs-spec-e-adr`.

**Por onde começar:** `diag-dependencia-num-cartao-so` e, em seguida, `diagnostico-dependencias-certas` destravam os outros de diagnóstico, dos quais `fim-do-teste-sem-espera` depende. `rust-formatacao` é o último: formata os arquivos de `commands/`, que quase todos os outros mexem.

### 4.2 Trabalho começado e não terminado

Dos 54 pacotes, só o `historico-tela` foi começado: falta nele o que depende de uma tela. Há também um trabalho pela metade, da CI: dividir o job do Windows em três (branch `ci/win-windows-em-tres`, só na VPS, sem revisão e parada desde 25/12). Trate como rascunho.

### 4.3 Achados sem pacote

Ninguém planejou estes consertos: não estão em `2026-12-pendentes/`. São leves, salvo onde diz. "Só lido" quer dizer que ninguém executou.

**Dados**

1. **Apagar pack onde a Lixeira pode não receber a pasta (parte do `pa-35`, alto; espera o dono).** Num pendrive, numa pasta de rede, com a Lixeira desligada ou com um pack grande demais, o Windows pode apagar de vez. A 1.1.4 só acertou o texto. **A** (recomendada): avisar e só apagar com uma confirmação própria. **B:** recusar. **C:** deixar como está. Junto com a resposta, reveja os textos que continuam sem a condição: `apagarDesc` e `feito` do Apagar pack (`packs.ts`), a lista do Remover e as frases de vários itens (`editor.ts`). Ninguém viu o Windows nesses quatro casos.
2. **"Tirar do pack…" apaga de vez a versão do pack (médio; só lido).** Acontece quando ela é diferente da do teste e nenhuma versão salva a guarda. `take_out_impl` (`commands/configs_places.rs`) passa a lista da Lixeira vazia a `delete_from_pack`. A janela avisa que fica a versão do teste, não que a outra se perde. Conserto: calcular a mesma lista de `take_out_of_pack` e receber a Lixeira por parâmetro, para os testes não usarem a do sistema. Registre na ADR-0078, item 7. Aproveite para dizer na tela que a versão do pack foi para a Lixeira: `migracao.nada`, `feitoToast` e a confirmação de **Marcar como pessoal** (`configs.ts`) também não dizem.
3. **Uma cópia pessoal mais nova pode ser trocada pela mais velha (médio; só lido; igual na 1.1.3).** Quem muda as teclas em **Testar como o jogador recebe** e, sem outro teste normal, usa **Tirar do pack e guardar aqui** ou salva o arquivo do teste no editor grava as teclas antigas por cima das novas. `take_out_of_pack` e `keep_personal_copy` (`commands/configs.rs`) chamam `store_from` sem comparar com o registro. O conserto `pb-24` só guarda a cópia que perde dentro do `sync`. Conserto: chamar `personal.sync` antes de ler a instância, como `give_back_to_pack`, ou levar a comparação e o `set_previous_aside` para dentro de `store_from`, o que cobre também o editor.
4. **Config de um mundo que vai no pack, marcada como pessoal numa versão antiga, não volta ao pack ao desmarcar (só lido).** `unmark_personal_impl` só devolve o que `is_pack_only` reconhece; a lista do teste também mostra `saves/<mundo>/serverconfig/`, e `fits` (`crates/warden-project/src/config_places.rs`) recusa **Trazer para o pack** ali. O arquivo fica no teste. Conserto: devolver também o que não pode ser trazido depois.
5. **A config que a conferência única da 1.1.4 poupa pode ser uma que saiu do pack de propósito (só lido).** `left_traces_of` (`crates/warden-instance/src/personal.rs`) olha a pasta da cópia guardada, não o arquivo. Uma config que saiu do pack desde o último teste, ao lado de uma que já foi pessoal, fica no teste local até alguém a apagar. É a escolha segura (ADR-0172); para fechar, confira o arquivo.
6. **Trazer com "Juntar" um arquivo da pasta do pack que está fora do índice apaga a cópia da instância (só lido).** Em `finish_apply` (`crates/warden-instance/src/capture.rs`), os caminhos de `plan.writes` não passam pelo filtro do índice. O texto combinado continua na pasta do pack. Conserto: exigir também `layout.files`.
7. **A sobra `.warden-delete-*.warden-tmp` pode entrar no Histórico e ir para o GitHub (só lido).** Só num pack importado com `.gitignore` próprio, sem as linhas do Warden. `exclude_restore_leftovers` (`crates/warden-versioning/src/repo.rs`) só exclui as de restauração. Não chega aos jogadores. Conserto: uma regra em memória igual para `.warden-delete-*.warden-tmp`.
8. **Pacote para servidor: mundo copiado pela metade conta como "já existe" (só lido, plausível).** Um script da 1.1.3 que parou no meio da cópia deixou o `level.dat_old`; o script novo o vê e pula o mundo. Saída: apagar a pasta do mundo no servidor e abrir de novo. Onde: `crates/warden-export/src/server_pack/scripts.rs`.

**Privacidade** (`crates/warden-diagnostics/src/redact.rs`)

9. **Nos logs, travamentos e relatos, o valor da linha de baixo pode ficar à vista (médio; executado no redator; igual na 1.1.3).** Depois de uma linha que termina em `token: Bearer` (ou em `hostname`, `user.name`, `--accessToken` ou `--username` sem valor), a regra toma o nome da chave de baixo pelo valor: `password: abcsenha` sai `<segredo> abcsenha`. O `x5-4` fechou isso só nas configs. Conserto: **somar** a cada regra uma versão que não passa da quebra de linha, mantendo as atuais, ou usar nos logs a união por linha de `redact_lines`. Não troque simplesmente o `\s`: um `--accessToken` com o valor embaixo deixaria de ser escondido. Teste com LF e CRLF.
10. **`forge-203.0.113.7`, colado com traço, fica à vista e libera o mesmo endereço com espaço no resto do texto (só lido).** `KnownVersions::learn` aceita qualquer número colado ao nome do loader. Conserto: aprender só versão plausível.
11. **Redação lenta em arquivo enorme, com a trava de leitura em `read_config` (a lentidão foi medida; em `read_config`, só lido).** O revisor da W-06 mediu 108 s para redigir 10 MB com IP, UUID e caminho em cada linha. Foi na VPS, em release, na branch `feat/w-06-log-do-jogador` (`c7cdcff5`), que não está na `main`. Do redator da `main` ele só mediu textos menores, com IP: 0,6 s em 1 MB e 3,2 s em 2 MB. Pela leitura, `in_version_param` (`redact.rs`) procura uma aspa para trás a cada endereço, e um JSON de uma linha só é redigido duas vezes. Conserto: limitar a procura, não repetir quando a linha é o texto inteiro e avaliar soltar a trava antes de redigir.
12. **Excesso e falta menores, vistos executando ou lendo:** numa config lida inteira, `hostname=` vazio sobre `port=25565` faz todo `port` do arquivo virar `<computador>`; nesse mesmo caso, o nome que a linha de baixo revela não é aprendido para as outras linhas; e `-Duser.name=joao` não é escondido quando o nome não é conhecido por outro caminho. Conserto: não aceitar como nome o que tem forma de chave da linha seguinte, e aceitar `-D` antes de `user.name`.

**App e telas**

13. **`app-diag-5`: Relatar problema espera quando o pack está ocupado (reproduzido por um agente).** `preview_impl` (`commands/report/mod.rs`) pega a trava de leitura, sem prazo, para ler nome, Minecraft e loader. O conserto é tirar a trava e ler dentro do `spawn_blocking` que já existe. Isso **muda como a trava do pack é usada**: decida com destaque e ajuste junto a linha em `lock_rule_tests/rules/already_compliant.rs` e o item 16 da ADR-0078.
14. **A análise da queda do servidor local espera a trava sem prazo (só lido).** `diagnose_crash` (`src-tauri/server_session.rs`), por `read_snapshot`. Parecido com o `rc3-9`, que está em `fim-do-teste-sem-espera`.
15. **Recolher e reabrir um grupo grande da lista de Mods leva a rolagem ao topo (medido; antigo).** O `useVirtualizer` de `ItemGroupTable.tsx` remonta sem `initialOffset`.
16. **`s5-32`: Limpar cache apaga o marcador do banco de metadados danificado** (`metadata.sqlite.corrompido`). Falta uma linha em `KEPT_IN_CACHE` (`commands/storage.rs`) e um teste.
17. **`s5-105`: uma mensagem para a IA pode sair com parênteses vazios** (`mod_changelog`, em `src-tauri/ai_tools/external.rs`).

**Testes e ferramentas**

18. **`lock_rule_tests`, caso `script_ids`:** ainda procura as portas seguidas do jeito antigo (`hold_next_ports`, em `support.rs`) e pode falhar no Windows com "sem portas seguidas livres". Conserto: andar para a frente, como o `consecutive_listeners` de `crates/warden-scripts/src/web.rs`.
19. **`geracao_que_falha_pausa_e_continuar_tenta_de_novo`** (§6): dar a cada servidor simulado uma faixa de portas só dele, em vez de "a seguinte à ocupada" (`free_port_from`). **Falhou pela terceira vez em 02/01/2027**, no Windows, na primeira tentativa da CI da `chore/v12-zbus-sem-excecao` (execução 53258725610: 4.015 passaram e 1 falhou), de novo com `server.EXITED_BEFORE_READY code=1`; passou na repetição do job, sem mexer no teste.
20. **`cargo xtask verify-installer`** (§6): ao desistir, dizer o que ficou na pasta instalada, se a chave de desinstalação existe e quais processos continuam vivos. Não aumente o prazo.
21. **xtask e chaves:** `env_without_secrets` tira as variáveis pelo final do nome (`_KEY`, `_TOKEN`, `_SECRET`, `_PASSWORD`), então uma chave nova com outro final chegaria ao `curl`; o `curl` do `e2e-driver` e o `tar` do JRE ainda herdam o ambiente; o `tar` do Windows só foi lido.

**Vindos das revisões da 1.1.5** (28/12/2026; são leves, salvo onde diz)

22. **Um bloqueio longo da CurseForge ou do Modrinth não tem teto (médio; executado pelo revisor do `fx-curseforge`).** Em `crates/warden-http/src/client.rs` (perto da linha 394), a resposta com a cota esgotada chama `limiter.block(&host, reset)` com o `X-Ratelimit-Reset` inteiro. O teto `max_rate_limit_wait` só vale para o 429 e o `Retry-After`. Um valor grande prende os pedidos seguintes àquele endereço até fechar o app; desde a 1.1.5 há um cliente só para a CurseForge, então todos os comandos dela esperam. No teste do revisor, com uma resposta simulada (`X-Ratelimit-Remaining: 0` e `X-Ratelimit-Reset: 3600`), o segundo pedido ainda esperava depois de 5 s. Ressalvas dele: tratou como detalhe, e não sabe se a CurseForge manda esses cabeçalhos (na pesquisa do projeto só há registro deles no Modrinth). Conserto: o mesmo teto ali.
23. **O aviso de mod recomendado mostra o id, não o nome (só lido).** `report_finding` (`commands/diagnostics/report.rs`, linha 314) só preenche `labels` para `AddDependency`. A tela diz "recomenda modmenu". O teste da interface usa um nome que o app não produz.
24. **Configs: o aviso fixo de gravação que falhou continua depois de descartar o texto (só lido).** `failureToasts`, em `ConfigEditor.tsx`, só é fechado na gravação seguinte. Conserto: fechá-lo também ao descartar.
25. **Três análises da exportação leem o disco na thread do Tokio (só lido).** `analyze_impl` em `commands/export_formats.rs` (linha 71), `commands/prism.rs` (79) e `commands/server_pack.rs` (190). A 1.1.5 tirou o resto. Conserto: o mesmo `block_in_place`.
26. **Desempenho: "anterior" é a outra versão testada por último, não a de número menor (só lido; desde a 1.1).** `comparison`, em `commands/perf_last.rs` (linha 268). Quem volta à 1.0.0 e a testa depois da 1.1.0 pode ler que a 1.0.0 ficou mais pesada que a 1.1.0. Conserto: ordenar por SemVer, como o Histórico.
27. **As conversas com a IA de um pack mandado para a Lixeira ficam no disco (médio; só lido).** `trash_impl` (`commands/packs.rs`, linha 329) não toca em `ai/<pack>`, que desde a 1.1.5 pode ter nomes de jogador (`learnedNames`). É preciso decidir: apagar junto, ou só quando o pack não puder mais voltar.
28. **`learnedNames` não cobre tudo (só lido).** Ficam de fora a conversa que parte de arquivo ou link, a antiga cujo log já foi apagado e o nome que só aparece no começo de um log maior que o teto de leitura. Conserto dos dois primeiros: aprender do texto cru ao começar (`ai_tools/initial.rs` e `standalone.rs`).
29. **Um erro ao reler as configurações troca a página inteira (só lido).** `SettingsLayout.tsx` testa `isError` antes de ver se já há dados, como o `pb-106` fazia com as chaves. Uma chave que está sendo digitada se perde.
30. **Sculk: uma conversa que não pôde ser relida perde a pergunta digitada (só lido).** Em `SculkPage.tsx` (linha 500), `conversation.isError` toma o lugar da conversa e do campo mesmo com dados já lidos.
31. **Exportar: a falha que acontece com a tela fora de vista não reaparece (só lido).** O erro vive no `useMutation` do painel (`ExportAction.tsx` e `FormatAction.tsx`), e `features/export/results.ts` só guarda o que deu certo.
32. **Mundos e dados do jogo: o que a ADR-0335 não resolve.**
    - **O Limpar desfaz a liberação com `!` (executado).** `complete_ignore_files` (`crates/warden-project/src/hygiene.rs`) escreve `/saves/` de novo. O Limpar da tela Publicar depende disso para tirar o mundo do índice: é preciso separar os dois usos. Uma tentativa de não escrever a linha foi desfeita por isso (`b08298ba`).
    - **Índice numa subpasta segue duas regras (só lido):** um arquivo novo de `sub/saves/` sai do índice, mas entra na versão.
    - **Voltar de versão sem salvar (executado):** o mundo que sai da pasta e volta depois de outra ação some do índice. O arquivo fica na pasta.
    - **Histórico danificado (executado):** com o HEAD apontando para um commit que não existe e um arquivo novo de `saves/`, a ação dá erro interno, por `index_in_head` (`worktree.rs`), em vez de tratar como nada distribuído.
    - **Nome do mundo com parênteses ou `+ $ ^ [ ]` (executado):** o `!` libera no git e não no packwiz, e nada avisa.
33. **Troca de maiúsculas das pastas ao voltar de versão (só lido).** O nome provisório `.warden-case-*` (`case_temp_name`, em `restore.rs`) não trata os nomes reservados do Windows. E nenhum teste cobre o disparo, em `pack_watch_start` (`commands/watch.rs`), da tarefa que devolve a pasta que ficou com ele; só a tarefa tem teste.
34. **Barreira de chaves: o que a ADR-0348 deixa passar.** A lista completa está nela. O que tem conserto possível:
    - **a redação do que vai para a IA não desfaz o `\_` (executado pelo revisor do `fx-chaves`):** `ghp\_…` escrito numa config ou nas notas de **Salvar versão**, que o `get_history` entrega, sai do computador à vista. No ataque dele, passaram 6 das 8 chaves falsas (em 2, sai só um pedaço). Ele julgou pouco provável: só acontece se a pessoa escrever a chave assim à mão ou a colar de um Markdown;
    - nas notas, passam espaço, quebra de linha, crases, `~~`, comentário HTML, etiquetas, link num trecho, invisíveis raros e o `_` de itálico no meio da chave (executado);
    - `sk-…`, `gh?_…`, `AIza…` e JWT com letra ou número colado antes passam em todo lugar, de propósito;
    - há alarme falso raro: `**Secret:** https://discord.gg/…` nas notas e nomes como `desk_sk-models-pack-for-minecraft-1.20` (executado);
    - **Tentar de novo** de uma Release pendente não confere o texto, que já está na tag.
35. **Jars dentro de jars levam a leitura a 527 MB (medido).** Um jar de 61 KB com oito níveis de 55 MB basta. `read_jar_bytes` (`crates/warden-jarmeta/src/read.rs`) só tem os tetos de `limits.rs`: 64 MiB por jar embutido e 512 MiB no total. Conserto: soltar o de fora antes de abrir o de dentro, ou baixar o total.
36. **Raio-x: os nomes de pacotes Java estão fora do teto de 64 MiB por jar (só lido).** `scanned.packages`, em `crates/warden-mixin/src/scan.rs` (linha 460), vem dos nomes de entrada do zip. Só o teto dos jars embutidos o segura.

**Testes e conferências que faltam**

37. **`lock_rule_tests`, caso `diagnostics_crash_get`** (`cases/no_network.rs`, `stored_diagnosis_that_asks_for_fabric_api`): prova que o resultado gravado não usa a rede, não que a trava é pega e solta antes dos jars.
38. **`rede_packs_inteiros`** (`crates/warden-mixin/tests/rede_corpus.rs`; baixa 1,8 GB, à mão, com `WARDEN_RAIOX_PACKS=1`): **rode antes da próxima versão que mexer no raio-x.** Desde a 1.1.5 cada classe conta uma vez, e o total esperado pode precisar de acerto. Não foi rodado para a 1.1.5.
39. **Exceção do `zbus`: retirada em 02/01/2027, para a 1.1.6**, com o `zbus` 5.19.3 (ADR-0345, "Retirada").
40. **Seis nomes de jogador que parecem reais, em seis arquivos de teste públicos** (médio; espera o dono): em `crates/warden-diagnostics/tests/corpus/`, `codex-neoforge-1-21-3-client`, `codex-forge-1-7-10-crash-report` e `codex-forge-crash-report`; em `corpus-assinatura/`, `fabric-1.20.1-configsync-desconectar-a`, `fabric-1.20.1-configsync-desconectar-b` e `fabric-1.20.1-mixin-vcc`. Os `FIXTURES.md` dizem que os nomes foram trocados. Recomendação: trocar por inventados; no histórico do git eles continuam.

**Vindos das revisões da 1.1.6** (02/01/2027)

41. **Voltar para esta versão falha quando um arquivo do destino é hoje uma pasta com subpasta (executado pelo revisor das bibliotecas; antigo, igual na libgit2 1.9.7 e na 1.9.8).** Exemplo: a versão tem `config/troca`, e hoje existe `config/troca/x/y.txt`. Em `crates/warden-versioning/src/restore.rs` (linha 346), `Transaction::apply` usa `fs::remove_dir`, que só tira pasta vazia: os arquivos já saíram, mas a subpasta vazia continua lá, e a volta para com "falha ao remover a pasta". No caso conferido nada se perdeu: a pasta ficou igual à última versão salva. O teste `arquivo_no_lugar_de_uma_pasta_e_pasta_no_lugar_de_um_arquivo` (`tests/restauracao.rs`) cobre um nível só. Conserto: remover antes as subpastas vazias, de dentro para fora, cada uma como um `Applied::RemovedDir`, para desfazer devolver todas. Uma pasta que ainda tem arquivo (um ignorado, por exemplo) tem que continuar barrando a volta, como no teste `arquivo_no_lugar_de_uma_pasta_com_ignorados_do_destino_desfaz_tudo`.
42. **A redação dos nomes tem teto: com nomes demais no mesmo texto, nenhum some (medido).** `literal_spans` (`crates/warden-diagnostics/src/redact.rs`, linha 945) põe a lista inteira numa expressão só. Acima do tamanho que a `regex` aceita, ela não compila, e o código só registra um aviso. O limite depende do tamanho dos nomes. Na lista de jogadores: com 16 caracteres (o máximo do jogo), funcionou com 12.000 e falhou com 15.000; com 12, 14.000 e 16.000; com 8, 20.000 e 30.000; com 5, funcionou com 40.000, o maior testado. Nas listas de usuário e de computador só se mediu com 12 caracteres: funcionou com 10.000 e falhou com 20.000. Os UUIDs tinham o mesmo defeito, com um teto bem menor, e saíram disso na 1.1.6 (`uuid_spans`, ADR-0350). Conserto: procurar em lotes, conferindo que os trechos achados são os mesmos de uma expressão só. O texto é varrido uma vez por lote: meça o tempo.
43. **Dois limites novos da libgit2 1.9.8, só com históricos mexidos fora do Warden (executados pelo revisor; aceitos).**
    - **Dois itens com o mesmo nome na mesma pasta:** a versão em que isso aparece não abre mais. Se for o HEAD, não dá para ver as alterações, voltar nem salvar. Se for só uma versão antiga, ela não abre nem compara, e `kept_in_versions` (`crates/warden-versioning/src/versions.rs`) falha no pack inteiro. O `git fsck` já chama isso de erro (`duplicateEntries`). O revisor não achou como o Warden criaria um histórico assim.
    - **Arquivo de mais de 2 GiB:** deixa de abrir depois de um `git gc` feito por fora na pasta do pack ("overly large object"). O Warden não compacta o histórico.

    Nada é apagado nos dois casos. A recusa é a própria correção de segurança: não há o que consertar, salvo uma mensagem que explique melhor do que a de `GIT_FAILED`.

**Recusado:** `core-secrets-discovery-3`, a raiz resolvida de novo a cada arquivo em `ensure_no_escape_through_links` (`crates/warden-core/src/path.rs`). É uma barreira de segurança e o ganho é incerto. Só reabra com medição no Windows.

## 5. Sobras dos pacotes que entraram

Nenhuma destas tem pacote nem é grave. As sobras da lista da 1.1.3 que ganharam pacote saíram daqui (estão em `2026-12-pendentes/`), e as que a 1.1.4 resolveu também.

### Privacidade e segredos

- **Senhas que a redação ainda não reconhece:** solta na linha de baixo, na mesma coluna do nome, sem `-` nem barra invertida; a parte depois de ` #` ou ` //`; a de baixo na forma `nome: valor`; a que continua na linha seguinte sem barra, ou entre três aspas (TOML); com espaço numa linha comentada; o resto depois de `& ; , [ ] { } < >` ou de uma aspa que fecha cedo; e os valores de uma lista aberta com `[`.
- **A busca nas configs procura no texto original:** se a IA buscar um texto que só existe dentro de uma senha, recebe a linha escondida, o que confirma que ele existe ali.
- **Conversas antigas** guardam a primeira mensagem, as respostas das ferramentas e os ids como foram enviados, e os reenviam se a conversa continuar. Só as perguntas são redigidas de novo, ao abrir ou enviar.
- **Endereço ainda à vista:** no nome do pack, por `get_pack_overview`; quando os dois primeiros números são os da versão do loader; e em **Copiar relatório**, na tela do travamento e no servidor do teste, que escondem sem conhecer as versões do pack.
- **Versão tomada por endereço:** a versão antiga do pack com quatro números, num teste antigo (`session_line`, em `src-tauri/ai_tools/read.rs`), e uma versão do NeoForge de outra linha, escrita com espaço.
- **Ids:** `issue:` e `version:` continuam sem redação. `mod_line` mostra à IA o nome redigido sem o sufixo do apelido: se ela o citar no lugar do id, a ferramenta diz que o mod não está no pack.
- Uma lição para quem mexer na redação: mudar o **texto** entregue às regras (de uma linha para o arquivo inteiro) muda o que elas escondem, mesmo sem mudar regra nenhuma. A pergunta é "existe texto em que o caminho novo mostra o que o antigo escondia?", e quem responde é um teste que compara os dois.

### Dados e gravação

- **`packs.json` recuperado:** um pack que sai da lista perde o último teste, os ajustes e perfis do teste, o repositório do GitHub e a nota de saúde (ficam só na cópia `packs.json.corrompido-*`), e o aviso não diz isso. Se ele mora numa `.warden-creating-*` com mais de um dia ou em `cache/staging` e não foi reaberto, a abertura seguinte o apaga.
- `startup_cleanup.rs` tira a lista de pastas protegidas uma vez, antes da thread; um pack aberto nesse instante não está nela. As `.warden-creating-*` fora da pasta padrão dos packs continuam no disco.
- `settings.json` salvo com BOM vai para a quarentena (`settings.rs`).
- **Arquivo que não voltou ao lugar:** a volta é manual. A frase de `project.INTERNAL` é genérica, o nome só aparece nos detalhes técnicos, e nenhuma tela lista as sobras `.warden-delete-*`.
- **Captura:** uma pasta que não pode ser listada ainda derruba a captura (`scan`, em `crates/warden-instance/src/baseline.rs`), e um arquivo mudado que continua preso impede o teste seguinte (`take_baseline`). No Windows, `managed_changes` diferencia maiúsculas, ao contrário de `release_unmarked` e `check_disk`.
- **Corte do `options.txt`** exatamente no fim de uma linha não dá para perceber; nos outros arquivos pessoais só se percebe o vazio.
- **Deixar de ser pessoal** num arquivo que só a lista do pack mostra sincroniza todas as pessoais (`give_back_to_pack`): outra config presa faz a ação falhar. Nada se perde.
- `take_out_of_pack` chama `kept_in_versions` (git2) no corpo assíncrono; a ARCHITECTURE §15 pede `spawn_blocking`, como em `kept_in_versions_impl`.
- **Localizar… e Abrir pack** (ADR-0202; `crates/warden-project/src/open.rs`): **Abrir pack** numa pasta movida e sem identificador ainda cria outro registro; um pack sem identificador e renomeado fora do Warden não é reconhecido em **Localizar…**; e outro pack com o mesmo nome e sem identificador, escolhido à mão, é aceito (risco aceito). `import` e `relocate` fazem a prévia da pasta direto numa thread do Tokio.
- **Apagar mundos de teste:** se a exclusão do mundo do servidor falha depois de o `level.dat` sair, o resto some da lista (Recriar instância o apaga). Com a lista ilegível, o botão de confirmar continua ativo e só fecha a janela (`DeleteWorldsDialog.tsx`).

### Busca do culpado

- `settle_interrupted` (`src-tauri/bisect_session.rs`): com o `bisect.json` ilegível, cancelar uma busca nova antes da primeira gravação deixa `bisect-base/` no disco até a próxima.
- `report_leftovers` registra só o código do erro, sem dizer qual pasta ficou.
- `base_jars` trata o manifesto ilegível como lista vazia, e a base sem manifesto sai como `instance.INTERNAL`.
- `load_to_update` (`crates/warden-diagnostics/src/graph/inferred.rs`) afasta o arquivo estragado com `fs::rename`; o antivírus pode impedir. Use `warden_core::rename_with_retry`.
- Uma busca pausada por versão antiga depois de "Continuar sem" ainda pode religar o mod descartado, e não avisa se o pack mudou.
- Quem tira o culpado do pack junto com bibliotecas que ninguém mais usa recebe `PACK_CHANGED` em "Continuar a busca sem".
- `test_quit_app` (`commands/test.rs`) mata o servidor local antes de cancelar a busca. Um teste cobre o caso.

### Diagnóstico

- `diagnostics_ignore` usa a gravidade do último relatório **gravado**, não a que a pessoa viu: se o aviso virar erro antes de a tela atualizar, o clique ignora o erro.
- O que já estava ignorado antes da 1.1.4 continua ignorado mesmo virando erro. Para valer a regra nova, volte a contar e ignore de novo.
- `check_snapshot` (`commands/diagnostics/mod.rs`) ainda lê o cofre no corpo assíncrono. O comentário de `travamento_e_lido_fora_da_thread_do_runtime` (`commands/xray/tests.rs`) diz o contrário.

### Exportar, publicar e servidor

- **Chave que falha sempre no cofre:** publicar fica parado, e **Chaves e contas** também não abre, porque `key_rows` (`commands/secrets.rs`) para na primeira que falha. Não dá para trocá-la nem removê-la por ali. A frase diz qual chave falhou, não que a publicação parou por causa da busca por segredos.
- Ao publicar de novo um envio que já tinha chegado, valem as notas daquele envio; um recado novo é ignorado sem aviso.
- `same_project` (`commands/publish.rs`) não registra a falha da CurseForge. Fechar o diálogo não interrompe a primeira busca.
- `PACK_OUT_OF_DATE` (`apps/desktop/src/i18n/errors/export.ts`) sugere fazer uma alteração no pack sem dizer que o arquivo que sumiu sai dele.
- **Pacote para servidor:** o SHA-256 final não olha o cancelamento; a pasta dos mods e o zip ocupam disco ao mesmo tempo; morto à força, o Warden pode deixar um `.warden-export-*` ao lado do destino. No `start.sh`, num disco que não diferencia maiúsculas, `World/` no servidor e `world/` no pacote não casam, e o mundo é copiado por cima. Pacotes já gerados têm o script antigo: gere de novo.

### Scripts com o servidor local

- **KubeJS 7 com o jogo e o servidor abertos:** `plan_reload` (`crates/warden-scripts/src/reload.rs`) usa o servidor web do jogo, e o servidor dedicado provavelmente não recarrega. É a pergunta 6 do dono, no índice dos pendentes.
- `server_scripts` (`commands/scripts.rs`) só tolera `NotFound`: um arquivo comum chamado `scripts` na pasta do servidor faz o teste com servidor falhar.
- Depois que o servidor fecha, os erros dele somem do painel. Um script salvo durante o preparo não chega ao teste aberto. Em "Só o servidor", recarregar a janela faz a tela voltar a oferecer **Editar na instância de teste**, e só ela barra a origem Instância.

### Desempenho

- `hash_file` (`crates/warden-instance/src/downloads.rs`) ainda calcula todos os hashes quando a cópia relê um arquivo.
- O job "Windows · desempenho (release)" não mede a primeira cópia: falta `-p warden-instance` no `cargo bench` do `testes-longos.yml`.
- Não medidos: o ganho no pacote para servidor e na instância do Prism, o SHA-256 a mais na exportação, a prévia da exportação e a janela que deixou de travar.
- Perda aceita (ARCHITECTURE §10.1): se o vigia do pack não ligar, ou se outro programa editar uma config até 750 ms depois de o Warden gravar, a árvore só se atualiza ao reabrir a seção ou na próxima mudança.

### Textos e documentação

- SPEC T11: a lista do que some ao recriar a instância não cita as capturas de tela, que o diálogo e a ADR-0120 citam.
- ARCHITECTURE §9.7, item 1: os sempre ligados também não podem precisar de nenhum item procurado.
- ARCHITECTURE §6.5 (a exceção da `PackTransaction`) e as provas de `config_mark_personal` e `config_keep_personal_out` (`lock_rule_tests/rules/no_network.rs`) não citam a Lixeira.
- ADR-0067, seção 3: não diz que a conferência do `options.txt` vale também no fim do jogo.
- `commands/bisect.rs`: os comentários de `bisect_resume` e `bisect_continue_without` não citam `PACK_CHANGED` nem `STATE_UNREADABLE`.
- `crates/warden-instance/src/materialize.rs`: o comentário de `nomes_diferentes_continuam_diferentes` ficou em cima do teste novo `config_desmarcada_compara_as_maiusculas_como_o_sistema`.

### Telas

- Grafo com a janela em até 1180 px: as linhas param 24 px antes do nó (`GUTTER = 72` em `FocusedGraph.tsx`, e `.ggutter` com 48 px em `design/system/components.css`).
- Com muitas linhas com **Atualizar** (mais altas), ir ao fim da lista de Mods pode parar um pouco antes. É conta, não medida.

### Nunca conferido na prática

- As telas no Windows, a olho, uma por uma; e o app com o jogo de verdade pelas mãos de uma pessoa, inclusive **Tirar do pack…** e **Trazer para o pack**.
- A Lixeira de verdade do Windows, nos casos comuns e nos quatro da §4.3, item 1.
- A caixa de aviso do Windows quando o Warden não consegue abrir (`startup_failure/windows.rs`).
- **Recarregar no jogo** com um servidor de verdade com KubeJS ou CraftTweaker: só houve o simulado.
- Uma instância criada de verdade pela 1.1.2: os testes montam o caso.
- O jogo morto no meio da gravação do `options.txt`.
- O Crash Assistant de verdade no modo "como o jogador recebe".
- Fechar o Warden no X durante uma gravação real no Windows.
- O ganho na lista de Meus packs e a rolagem de Mods com imagem no Windows: os números saem no job "Windows · desempenho (release)" dos Testes longos. Se a rolagem (CA-T06-05) ou "abrir o pack de 300 mods" passar do limite ali, desfaça o commit `ed6c9f05`, que só mudou a medida; não afrouxe a meta.
- O jogo aberto com a Fabric API original e a Forgified juntas (veio da leitura do Connector).

## 6. Testes instáveis conhecidos

Falham às vezes sem defeito no app. A CI não repete testes sozinha (`retries = 0` em `.config/nextest.toml`): repita só o que falhou (`gh run rerun <id> --failed`). Repetir libera a CI, não conserta o teste. Se o mesmo falhar duas vezes seguidas, investigue.

Na 1.1.5, a CI completa do commit da versão (`8b268ab9`), no Linux e no Windows, passou na primeira tentativa, sem repetir nada (execução 52288523979).

| Teste | O que acontece | Situação |
|---|---|---|
| `reloadSession` (visto em `e2e/full-flow.e2e.ts`; 43 arquivos o usam) | A cópia antiga do app ainda vive, a instância única fecha a nova e o gancho estoura em 60 s | Pacote `e2e-reabrir-espera-o-app-fechar` |
| `e2e/perf-profile.e2e.ts`, resumo do spark | O arquivo de `WARDEN_E2E_OPEN_URL` é lido vazio: o teste espera ele existir, não ter conteúdo | Pacote `e2e-endereco-aberto-lido-inteiro` |
| `ImportPage.test.tsx`, "importa com nome, itens marcados…" | Confere um sinal passageiro (`isInvalidated`); falhou uma vez | Pacote `importar-tela` (`pb-135`) |
| `crates/warden-launcher/tests/processor_do_motor.rs`, `processor_travado_e_encerrado_no_limite` | O Java falso tem 5 s para conectar | Risco lido no código. Pacote `launcher-teste-do-processor-lento` |
| Windows: `bisect_session::tests::geracao_que_falha_pausa_e_continuar_tenta_de_novo` | Falhou três vezes: em 27/12 (1 de 3.892), em 28/12 (1 de 4.001, execução 52243593210) e em 02/01/2027 (1 de 4.016, execução 53258725610, 1ª tentativa). Nas três, `bisect.TEST_WORLD_FAILED` com `server.EXITED_BEFORE_READY code=1`, e passou na repetição | Causa provável, só lida: outro teste pega a porta seguinte. §4.3, item 19 |
| `bisect_session::tests::fechar_o_app_com_o_servidor_da_rodada_aberto_pausa_sem_veredito` | O servidor simulado fechou antes de ficar pronto: uma vez no Windows da CI (52098415514, 1ª rodada) e na VPS | Parece a mesma causa da linha acima |
| `warden-export`, `ca_t19_06_conformidade_…` (`tests/server_pack/conformidade.rs`) | "Porta já em uso": na VPS e uma vez na CI (52169225932) | `free_port` solta a porta antes de o servidor simulado usá-la (lido) |
| Windows: a máquina do GitHub | Perdeu a comunicação e não deixou registro (52200704981, 28/12) | Repita só o job |
| Windows: etapa `cargo xtask verify-installer` | A desinstalação não terminou em 120 s em duas execuções de 27/12; costuma levar cerca de 1 s. Passou nas repetições | Causa desconhecida. §4.3, item 20 |
| Windows: `bisect_server`, `ca_t25_06_acha_o_culpado_pelo_servidor_local` | Prazo curto numa máquina lenta: 1 falha em 25 rodadas | Prazo aumentado na 1.1.3; não voltou a falhar |
| Windows: `lock_rule_tests`, `script_ids` | Procura 10 portas seguidas por sorte | Ainda não falhou na CI. §4.3, item 18 |
| Só na VPS: tempos de `e2e/perf/pack-grande.e2e.ts` | Estouram o limite por lentidão da máquina | Vale o resultado da CI |
| Só na VPS: `Bisect.test.tsx`, `SculkLayout.test.tsx`, `LauncherFormatPanel.test.tsx` e `AiProviders.test.tsx`, os primeiros testes do arquivo | Estouram a espera com a máquina carregada | Passam na CI. Causa provável: a tela é carregada só na primeira navegação, e o Vite a transforma no meio da espera; importar os módulos no topo do arquivo funcionou numa rodada local de `SculkLayout`, mas não foi aplicado |
| Só na VPS: `ConfigForm.rendering.test.tsx`, "buscar no arquivo não redesenha as linhas que continuam na tela" | Estoura o prazo de 15 s (16,5 s numa rodada com só cinco arquivos) | Passa na CI, no Linux e no Windows |
| Só na VPS: `warden-http`, `cancelar_interrompe_e_fecha_a_conexao` | Falhou uma vez no `cargo xtask check` | Passou no nextest inteiro em seguida |
| `warden-versioning`, `ca_t18_02…` | Falha com `cargo test`, que não captura o registro | Não é instável: use o nextest, como a CI |

**Deixaram de ser instáveis na 1.1.5:** `configs-busca.e2e.ts` (CA-T12-07), que mostrava um defeito do app, já consertado, e "cria um pack Forge 1.20.1…" na VPS.

**Deixaram de ser instáveis na 1.1.4:** as portas do KubeJS em `warden-scripts` no Windows e "recolher Mods não deixa Resource packs em branco", em `pack-grande.e2e.ts`. O segundo era defeito do app, ao contrário do que este registro dizia: a rolagem era cortada quando o grupo recolhia (`docs/DESEMPENHO.md`, "A rolagem que voltava sozinha").

## 7. A conferência automática do GitHub

Os oito pedidos que a deixam mais rápida (nº 2 a 9) entraram na `main` em 26/12/2026, por ordem do dono, num envio só, depois de uma revisão do conjunto e de uma CI completa. Com eles foram dois acertos: `d54438f7` (documentação) e `5de854d7` (o `curl` e o `tar` do sistema não recebem as chaves no `cargo xtask test-network`). Nada disso muda o app instalado.

| Pedido | O que faz |
|---|---|
| #5 | Só a `main` grava o cache de compilação ([ADR-0190](../decisions/0190-cache-de-compilacao-so-da-main.md)) |
| #6 | Baixa prontas as ferramentas do cargo ([ADR-0191](../decisions/0191-ferramentas-do-cargo-prontas.md)) |
| #9 | O E2E do Linux roda em 3 máquinas ([ADR-0198](../decisions/0198-e2e-do-linux-em-fatias.md)) |
| #7 | O cargo para de recompilar o que já está pronto |
| #3 | Apaga Android, .NET e Haskell só com o repositório privado |
| #2 | O E2E do Linux compila o app uma vez só |
| #4 | Testa a interface sem preparar Rust, Go, apt e packwiz |
| #8 | Baixa as dependências do sistema com prazo e troca de espelho |

**Depois da junção:** a CI da `main` em `5de854d7` ficou verde no Linux e no Windows. O job do Windows precisou de uma repetição, pela instabilidade das portas do KubeJS, já consertada. O teste com o jogo de verdade (`smoke-game.yml`, 20 combinações), que não rodava desde outubro, passou no mesmo commit.

**Como funciona hoje:**

- **Toda branch** roda actionlint, gitleaks, os testes da interface, os do Rust, o check e o E2E do Linux em três partes: perto de 15 minutos com o cache quente.
- **O Windows** só roda na `main`, em pedido de mudança com o rótulo `windows`, em push cujo último commit traga `[ci windows]` ou quando a CI é disparada à mão. Em 27/12 levou de 31 a 35 minutos com o cache da `main`; em 26/12, 40 com o cache, 54 sem cache e 66 numa repetição na `main`. O job roda todas as etapas mesmo quando uma falha: procure "=== Resumo do check" no fim do log.
- **Os Testes longos** têm agenda própria (`testes-longos.yml`): todo dia às 06:30 UTC, só com código novo na `main`, e segunda às 06:00 UTC. Não é um agente que os dispara.

**Código só de um sistema precisa da CI com Windows antes de entrar.** O Linux só vê o ramo `cfg(unix)`: na 1.1.4, um auxiliar de teste passou em tudo e reprovou no clippy do Windows. Com `cfg(windows)`, `cfg(unix)`, `cfg(not(...))` ou `target_os`, ponha `[ci windows]` no último commit. O clippy para no primeiro alvo que não compila, e um erro pode esconder outros.

**O que ainda não foi provado:** o teste `rede_instala_os_pacotes_prontos` só roda no job de rede dos Testes longos (veja o resultado no GitHub), e ninguém rodou o `cargo xtask setup` novo no computador do dono. O que falta fazer está na §4.2 (Windows em três), na §4.3, item 21, e nos pacotes `xtask-ci-e-instalador` e `ci-publicar-em-repositorio-privado`.
