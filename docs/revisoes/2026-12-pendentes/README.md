<!-- gerado por gera-pendentes.py -->

# Consertos que ficaram para depois da 1.1.4

A revisão completa de dezembro de 2026 planejou mais consertos do que fez. Esta pasta guarda os que **não entraram na versão 1.1.4**, um por arquivo: 74 pacotes, com 218 achados (40 de gravidade média, 178 de gravidade baixa).

A 1.1.4 saiu sem eles por decisão do dono do projeto, em 26/12/2026: ele vai fazê-los depois. O registro da revisão, com o que entrou e as sobras conhecidas, está em [`../2026-12-revisao-completa.md`](../2026-12-revisao-completa.md).

## Como ler

- Cada arquivo é um **pacote de conserto**: um ou mais defeitos (os achados) que mexem nos mesmos arquivos e por isso se consertam juntos, numa branch só, com um teste que falha antes do conserto.
- Os achados foram conferidos **por leitura**, no código da versão 1.1.3 (commit `5037aa18`); nos poucos em que alguém executou, o arquivo diz. Os números de linha são desse commit. O código mudou com a 1.1.4: antes de consertar, confira no código de agora se o defeito ainda existe e onde está.
- **Prova**, **Plano de conserto** e **Notas do planejamento** foram escritos por agentes de revisão. São ponto de partida, não verdade conferida.
- **Depende de:** o pacote só começa depois que os citados estiverem na `main`, porque mexem nos mesmos arquivos ou um usa o que o outro cria. Onde as notas falam de "arquivos divididos", vale a mesma ordem.
- **O que o conserto pode alterar:** os arquivos (e o trecho de cada um) que o planejamento reservou para o pacote. Precisou de outro arquivo? O plano não previu: olhe com cuidado.
- **Gravidade:** alto = perda de arquivo de quem usa, vazamento de dado ou função principal quebrada; médio = defeito que atrapalha e tem saída; baixo = texto, caso raro, teste ou documentação.
- Nas notas aparecem palavras do trabalho da revisão: "frente" e "faixa" eram as linhas de trabalho em paralelo; "tronco" era a branch que juntava os consertos antes de irem para a `main`; "onda" era um lote de pacotes. Nada disso existe mais: leia como história.
- Caminhos que começam com `<registros da revisão>`, e também `para-depois.md` e os que começam com `pendentes/`, `consertos`, `ondas/` ou `achados/`, ficam fora do repositório, na máquina em que a revisão rodou. Estão citados só para dizer de onde a informação veio.
- Quando dois revisores viram o mesmo defeito, o arquivo mostra os dois registros, e a contagem considera um só.
- **Notas de 27/12/2026:** depois de escritos os planos, a conferência das notas da 1.1.4 releu alguns pontos no código dessa versão. Onde achou diferença, o arquivo traz uma nota com essa data ("Nota de 27/12/2026" no pacote, "Reconferido em 27/12/2026" no achado). Não se confirmou: `pb-9`; continua na contagem até alguém conferir com um teste.

## Os pacotes

Em ordem de gravidade. A coluna "Depende de" mostra só o que também está pendente (a lista inteira está no arquivo do pacote).

| Pacote | Gravidade | Achados | Onde mexe | Depende de | O que conserta |
|---|---|---|---|---|---|
| [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md) | média | 3 | app (Rust), documentação | `curseforge-chave-e-cliente` | Fechar o Warden espera a criação de um pack terminar, mostra o aviso na tela, e downloads cortados não ficam no disco |
| [`configs-busca-nao-pisca`](configs-busca-nao-pisca.md) | média | 1 | interface | nada | A busca nas configs não apaga os resultados enquanto procura de novo |
| [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) | média | 4 | app (Rust), documentação | nada | Uma chave da CurseForge aprovada no Testar volta a valer na hora, e testar o pack não baixa de novo as mesmas informações dessa loja |
| [`mods-imagem-da-curseforge-na-lista`](mods-imagem-da-curseforge-na-lista.md) | média | 2 | app (Rust), interface, testes de tela, documentação | `curseforge-chave-e-cliente` | A lista de Mods mostra a imagem dos mods que vieram da CurseForge |
| [`versoes-mundos-fora-da-versao-salva`](versoes-mundos-fora-da-versao-salva.md) | média | 1 | warden-versioning, warden-packwiz, documentação | nada | Depois de voltar uma versão, os mundos de teste não entram na próxima versão salva |
| [`xtask-ci-e-instalador`](xtask-ci-e-instalador.md) | média | 3 | xtask, CI, documentação | nada | O duplo clique da versão de teste volta a achar o instalador, e as ferramentas de conferência não falham à toa |
| [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) | média | 4 | app (Rust) | `app-fechar-espera-criar-pack` | Apagar o pack ou recriar a instância não passa por cima de um teste em andamento nem de um mundo que não pôde ser lido |
| [`atualizacoes-alvo-certo`](atualizacoes-alvo-certo.md) | média | 5 | app (Rust), warden-project, interface | `mods-imagem-da-curseforge-na-lista` | Trocar o Minecraft ou o loader do pack descarta as atualizações da versão antiga |
| [`configs-aparencia`](configs-aparencia.md) | média | 4 | interface, testes de tela, warden-configs | `configs-gravacao-avisada` | Textos longos em Configs não cobrem nem empurram o que está ao lado |
| [`configs-gravacao-avisada`](configs-gravacao-avisada.md) | média | 3 | interface | nada | Se uma config não pôde ser salva, o Warden sempre avisa |
| [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) | média | 1 | app (Rust), warden-diagnostics | `diag-fabric-api-com-o-connector` | Na maioria dos casos, uma dependência que falta aparece uma vez só e desconta pontos uma vez só |
| [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) | média | 1 | warden-diagnostics, app (Rust) | nada | Depois de um travamento, o botão leva à Fabric API certa nos packs com o Sinytra Connector |
| [`diag-mod-recomendado-que-falta`](diag-mod-recomendado-que-falta.md) | média | 1 | interface | nada | O aviso de um mod recomendado que falta diz qual é o mod |
| [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md) | média | 6 | warden-diagnostics, app (Rust) | `curseforge-chave-e-cliente`, `diag-fabric-api-com-o-connector`, `diag-dependencia-num-cartao-so` | A verificação para de acusar falta de mod que já está no pack |
| [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md) | média | 3 | warden-diagnostics, app (Rust), interface | `curseforge-chave-e-cliente`, `diag-mod-recomendado-que-falta`, `diag-fabric-api-com-o-connector` e mais 3 | A verificação diz "está desligado" ou "não deu para confirmar" em vez de "falta no pack" |
| [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md) | média | 2 | app (Rust), warden-diagnostics | `curseforge-chave-e-cliente`, `diag-fabric-api-com-o-connector`, `diag-dependencia-num-cartao-so` e mais 1 | Um mod em .zip não impede mais a verificação completa do pack |
| [`e2e-firmes`](e2e-firmes.md) | média | 6 | testes de tela | `configs-aparencia` | Os testes automáticos de tela conferem o pack certo e não falham por causa de animação |
| [`e2e-reabrir-espera-o-app-fechar`](e2e-reabrir-espera-o-app-fechar.md) | média | 1 | testes de tela, interface, documentação | nada | Os testes que fecham e reabrem o app esperam a cópia antiga sair |
| [`export-resultado-ao-voltar`](export-resultado-ao-voltar.md) | média | 1 | interface | nada | Voltar para Exportar mostra onde ficou o arquivo de uma exportação que terminou enquanto você estava em outra tela |
| [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md) | média | 3 | app (Rust), documentação, interface | `curseforge-chave-e-cliente`, `diag-fabric-api-com-o-connector`, `diagnostico-mod-em-zip` e mais 4 | O fim do teste não fica parado esperando outra tarefa do pack |
| [`forge-arquivos-inteiros`](forge-arquivos-inteiros.md) | média | 6 | third_party, warden-launcher, documentação, warden-core | `processos-sem-chaves` | Um Forge cortado no meio do download é percebido e baixado de novo, e os erros dizem a causa certa |
| [`historico-tela`](historico-tela.md) | média | 5 | interface, warden-versioning, app (Rust) | nada | Salvar versão não perde as notas digitadas quando algo falha |
| [`ia-conversa-ocupada`](ia-conversa-ocupada.md) | média | 3 | app (Rust) | nada | Apagar uma conversa do Sensor Sculk na hora da resposta não a traz de volta |
| [`ia-leitura-completa`](ia-leitura-completa.md) | média | 6 | app (Rust), warden-diagnostics | `ia-conversa-ocupada` | O Sensor Sculk sabe quando leu só uma parte do arquivo e lê o log de qualquer jogador |
| [`ia-proposta-avisa-beta-e-lixeira`](ia-proposta-avisa-beta-e-lixeira.md) | média | 2 | interface | nada | A janela de aplicar uma proposta do Sculk avisa quando o mod é beta ou quando o arquivo vai para a Lixeira |
| [`importar-cancelar-e-nomes`](importar-cancelar-e-nomes.md) | média | 6 | warden-import, app (Rust) | `remover-e-lixeira` | Cancelar uma importação para na hora, e nomes que o Windows não aceita não derrubam a importação |
| [`processos-sem-chaves`](processos-sem-chaves.md) | média | 3 | warden-core, warden-secrets, warden-launcher, warden-java | `launcher-teste-do-processor-lento` | As chaves do ambiente deixam de chegar ao jogo, aos mods, ao servidor e aos instaladores |
| [`raio-x-jars-estranhos`](raio-x-jars-estranhos.md) | média | 3 | warden-jarmeta, warden-mixin | nada | Um arquivo de mod malfeito não gasta a memória do computador, e "1.8-1.12.x" é entendido |
| [`remover-e-lixeira`](remover-e-lixeira.md) | média | 4 | warden-packwiz, warden-project | `versoes-mundos-fora-da-versao-salva` | Remover e limpar usam a Lixeira direito, sem trabalho repetido e sem confundir o OneDrive com atalho |
| [`travou-causa-certa`](travou-causa-certa.md) | média | 3 | warden-diagnostics, app (Rust) | `curseforge-chave-e-cliente`, `diag-fabric-api-com-o-connector`, `diag-dependencia-num-cartao-so` e mais 3 | "Por que travou" para de culpar um mod que só deu um aviso sem importância |
| [`trocar-versao-e-previa`](trocar-versao-e-previa.md) | média | 2 | warden-project, app (Rust), interface | `ia-conversa-ocupada`, `remover-e-lixeira` | O Sensor Sculk consegue atualizar mod muito desatualizado da CurseForge, e a prévia reconhece mod vindo da outra loja |
| [`ci-publicar-em-repositorio-privado`](ci-publicar-em-repositorio-privado.md) | baixa | 1 | xtask, CI, documentação | nada | Publicar uma versão continua funcionando se o repositório voltar a ser privado |
| [`e2e-endereco-aberto-lido-inteiro`](e2e-endereco-aberto-lido-inteiro.md) | baixa | 1 | testes de tela | nada | Dois testes de tela esperam o app terminar de escrever antes de ler |
| [`testes-criar-pack-na-maquina-lenta`](testes-criar-pack-na-maquina-lenta.md) | baixa | 1 | interface | nada | O teste da criação de um pack Forge deixa de reprovar sempre na máquina de desenvolvimento, com a causa descoberta |
| [`abrir-e-criar-pack`](abrir-e-criar-pack.md) | baixa | 6 | interface, warden-project | `ia-proposta-avisa-beta-e-lixeira`, `adicionar-arquivo-e-loja`, `publicar-e-servidor-textos` | Abrir e criar pack explicam o erro certo e não somem com avisos importantes |
| [`adicionar-arquivo-e-loja`](adicionar-arquivo-e-loja.md) | baixa | 6 | warden-project, interface | nada | Adicionar mods não aceita o que o pack não vai carregar e não fica preso em "Lendo 0 arquivos" |
| [`adicionar-tela`](adicionar-tela.md) | baixa | 2 | interface, testes de tela | `mods-imagem-da-curseforge-na-lista`, `adicionar-arquivo-e-loja` | As colunas da Loja ficam alinhadas |
| [`captura-descartar-diz-o-que-ficou`](captura-descartar-diz-o-que-ficou.md) | baixa | 1 | warden-instance, app (Rust), interface | nada | Descartar diz quais arquivos não voltaram porque outro programa os segurava |
| [`captura-diz-a-verdade`](captura-diz-a-verdade.md) | baixa | 2 | interface | `captura-descartar-diz-o-que-ficou` | "O que mudou durante o teste" diz quando um arquivo foi apagado ou quando não há texto para comparar |
| [`chaves-e-contas-tela`](chaves-e-contas-tela.md) | baixa | 2 | interface | nada | A chave que você está digitando não some por causa de um erro de leitura |
| [`configs-busca-e-marcas`](configs-busca-e-marcas.md) | baixa | 5 | warden-configs, warden-scripts, warden-server, warden-project | nada | A busca de configs volta a ficar atual sozinha depois de uma falha |
| [`configs-tela`](configs-tela.md) | baixa | 3 | interface | `configs-busca-nao-pisca`, `configs-gravacao-avisada`, `configs-aparencia` | Configs leva à opção clicada e mostra a comparação de agora |
| [`console-leitura`](console-leitura.md) | baixa | 2 | interface | nada | O console do teste mostra sempre as últimas linhas |
| [`culpado-falhas-e-textos`](culpado-falhas-e-textos.md) | baixa | 4 | warden-bisect, interface, app (Rust) | nada | A busca do culpado separa melhor falhas parecidas e mostra só o servidor do próprio pack |
| [`culpado-testes-firmes`](culpado-testes-firmes.md) | baixa | 3 | app (Rust) | `culpado-falhas-e-textos` | Os testes automáticos da busca do culpado provam o que dizem |
| [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md) | baixa | 2 | app (Rust), documentação | `curseforge-chave-e-cliente`, `diag-fabric-api-com-o-connector`, `diag-dependencia-num-cartao-so` e mais 6 | Testar em outro modo e cancelar não troca a verificação completa por uma rápida |
| [`erros-sem-pasta-do-usuario`](erros-sem-pasta-do-usuario.md) | baixa | 2 | warden-core, warden-launcher, warden-server, warden-instance | `processos-sem-chaves`, `forge-arquivos-inteiros` | Os detalhes técnicos dos erros nunca mostram a sua pasta de usuário |
| [`export-sem-carregar-tudo-na-memoria`](export-sem-carregar-tudo-na-memoria.md) | baixa | 1 | warden-export, app (Rust), documentação | `processos-sem-chaves`, `exportar-sem-prender` | Exportar um pack com arquivos próprios enormes não enche a memória do computador |
| [`exportar-sem-prender`](exportar-sem-prender.md) | baixa | 2 | warden-export, app (Rust) | nada | Exportar um pack grande não deixa o resto do app esperando |
| [`fechar-espera-a-janela`](fechar-espera-a-janela.md) | baixa | 1 | app (Rust), documentação | `app-fechar-espera-criar-pack` | Fechar o Warden espera a pergunta sobre configs não salvas antes de cancelar tarefas |
| [`ia-modelo-aposentado`](ia-modelo-aposentado.md) | baixa | 1 | warden-ai, interface | `ia-motor-e-respostas` | Conversa com um modelo de IA que saiu do ar diz o que fazer |
| [`ia-motor-e-respostas`](ia-motor-e-respostas.md) | baixa | 4 | warden-ai, app (Rust) | `ia-conversa-ocupada`, `ia-leitura-completa` | O Sensor Sculk não descarta resposta boa nem aceita resposta cortada |
| [`importar-tela`](importar-tela.md) | baixa | 5 | app (Rust), interface, documentação | `app-fechar-espera-criar-pack`, `apagar-e-recriar-pack`, `java-escolha-e-download` | Digitar o nome na importação não engasga, e o erro some quando você corrige |
| [`java-escolha-e-download`](java-escolha-e-download.md) | baixa | 6 | app (Rust), warden-java, interface, documentação | `app-fechar-espera-criar-pack`, `apagar-e-recriar-pack` | O Java escolhido para um pack não é apagado à toa, e um Java com problema não para os outros |
| [`launcher-teste-do-processor-lento`](launcher-teste-do-processor-lento.md) | baixa | 1 | warden-launcher | nada | O teste do instalador do Forge travado não reprova mais em máquina lenta |
| [`mods-iniciais-tudo-ou-nada`](mods-iniciais-tudo-ou-nada.md) | baixa | 1 | warden-project | `adicionar-arquivo-e-loja` | Mods iniciais: ou entram todos, ou a tela diz a verdade |
| [`moldura-e-avisos`](moldura-e-avisos.md) | baixa | 4 | design, interface, testes de tela, app (Rust) | `export-resultado-ao-voltar` | A janela não fica menor do que a tela aguenta e os avisos não cobrem os botões |
| [`packwiz-copia-de-trabalho`](packwiz-copia-de-trabalho.md) | baixa | 3 | warden-packwiz-cli, warden-project | nada | Colar um link da CurseForge não falha por causa de um nome estranho no índice |
| [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md) | baixa | 1 | app (Rust) | `publicar-previa-mais-rapida`, `fim-do-teste-sem-espera`, `apagar-e-recriar-pack` e mais 1 | Publicar avisa "versão não testada" também nos packs que guardam menos dados no índice |
| [`publicar-e-servidor-textos`](publicar-e-servidor-textos.md) | baixa | 2 | interface | `export-resultado-ao-voltar` | Publicar e o pacote de servidor não afirmam o que não conferiram |
| [`publicar-previa-mais-rapida`](publicar-previa-mais-rapida.md) | baixa | 1 | app (Rust) | nada | A prévia de Publicar abre mais depressa em packs com muitos mods da CurseForge |
| [`saude-e-travamentos-textos`](saude-e-travamentos-textos.md) | baixa | 3 | interface, testes de tela | nada | Pequenos acertos de texto e alinhamento em Saúde do pack e Travamentos |
| [`sculk-foco-e-lista`](sculk-foco-e-lista.md) | baixa | 4 | interface | nada | No Sensor Sculk, o foco vai para a conversa aberta e a lista não some sozinha |
| [`tarefas-espera-do-outro-servidor`](tarefas-espera-do-outro-servidor.md) | baixa | 1 | app (Rust), interface | nada | Tarefas diz que está esperando o servidor de outro pack fechar |
| [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md) | baixa | 2 | app (Rust), warden-java, documentação, interface | `apagar-e-recriar-pack`, `publicar-aviso-nao-testada`, `forge-arquivos-inteiros` e mais 3 | Uma versão do Minecraft que o Warden ainda não conhece abre no Java automático |
| [`teste-tela-jogo-fechado`](teste-tela-jogo-fechado.md) | baixa | 5 | interface | `fim-do-teste-sem-espera` | A tela do teste percebe que o jogo já fechou |
| [`testes-rust-firmes`](testes-rust-firmes.md) | baixa | 5 | app (Rust), warden-project, warden-instance, warden-import | `export-sem-carregar-tudo-na-memoria`, `teste-minecraft-fora-da-tabela`, `importar-cancelar-e-nomes` e mais 1 | Testes automáticos que podiam reprovar sem defeito, ou passar com defeito, ficam confiáveis |
| [`ui-pasta-que-volta-e-grafo-atual`](ui-pasta-que-volta-e-grafo-atual.md) | baixa | 2 | interface, documentação | `moldura-e-avisos` | A tela volta a se atualizar quando a pasta do pack reaparece, e o grafo não mostra dado velho |
| [`versoes-remover-sem-ler-tudo`](versoes-remover-sem-ler-tudo.md) | baixa | 1 | warden-versioning, warden-project | `versoes-mundos-fora-da-versao-salva` | A janela de remover um mod abre rápido mesmo com arquivos próprios muito grandes |
| [`docs-arquitetura`](docs-arquitetura.md) | baixa | 7 | documentação, interface, design | `curseforge-chave-e-cliente`, `fim-do-teste-sem-espera`, `diagnostico-relatorio-por-modo` e mais 2 | A descrição da arquitetura diz o que o código faz |
| [`docs-desempenho`](docs-desempenho.md) | baixa | 5 | warden-project, warden-packwiz, documentação | `versoes-remover-sem-ler-tudo` | O documento de desempenho tem os números do Windows e não acusa estouro que não existe |
| [`docs-spec-e-adr`](docs-spec-e-adr.md) | baixa | 6 | documentação, warden-modrinth | nada | A especificação diz o que as telas mostram hoje |
| [`e2e-depois-dos-prs`](e2e-depois-dos-prs.md) | baixa | 2 | interface, testes de tela | `e2e-reabrir-espera-o-app-fechar`, `moldura-e-avisos` | Os testes de tela não usam a Lixeira de verdade e mostram o erro certo |
| [`rust-formatacao`](rust-formatacao.md) | baixa | 1 | xtask, documentação, app (Rust) | `curseforge-chave-e-cliente`, `xtask-ci-e-instalador`, `ci-publicar-em-repositorio-privado` e mais 70 | A conferência automática de formato passa a enxergar todos os arquivos do app |

## Perguntas que esperam o dono

Enquanto não houver resposta, nada disto muda no app. Em todas, a opção A é a que a revisão recomendou.

1. **Botão "Ignorar todos" na Saúde do pack.** Num pack antigo, dezenas de mods aparecem como "sem versão nova" e hoje se ignora um por um. A: sim, em cada grupo que já deixa ignorar. B: só no grupo "sem versão nova". C: não.
2. **O aviso amarelo no topo do pack quando só sobram mundos e capturas de tela.** A: o aviso some. B: continua. C: fica, sem a cor amarela.
3. **Atalho no lugar da pasta `mods` ou `config` do pack.** Hoje o Limpar trata o atalho como sobra e o tira com um clique. A: mostrar desmarcado e explicar. B: marcado, com confirmação só para ele. C: como está.
4. **Branches de trabalho que sobraram no GitHub.** A: apagar as que já estão inteiras na `main` e as que só serviram para medir tempo. B: só as que já estão inteiras na `main`. C: nada. (As temporárias já juntadas ele autorizou apagar antes.)
5. **Apagar pack onde a Lixeira pode não receber a pasta** (pendrive, pasta de rede, Lixeira desligada, pack maior que o limite). A 1.1.4 corrigiu só o texto das janelas de Apagar pack, Remover e Limpar (elas dizem que a Lixeira pode não receber o item); o que elas fazem não mudou. A: avisar que a pasta pode ser apagada de vez e só apagar com uma confirmação própria. B: recusar e pedir que se apague pelo Explorador de Arquivos. C: como está. Em A e B, Remover e Limpar também deixam de apagar de vez.
6. **Recarregar os scripts com o jogo e o servidor local abertos ao mesmo tempo (KubeJS 7).** A SPEC manda recarregar pelo servidor web do jogo, e nesse caso o servidor local provavelmente não recarrega os scripts de servidor. A: com o servidor local aberto, recarregar pelo console dele (muda a SPEC e a ARCHITECTURE). B: como está. Apareceu num conserto da 1.1.4 e nada disso foi testado com um servidor de verdade.
