# Registro de decisões (ADRs)

Formato e regras em [ADR-0001](0001-registro-de-decisoes.md). "Decisão do dono" só muda com nova decisão do dono.

| ADR | Título | Origem |
|---|---|---|
| [0001](0001-registro-de-decisoes.md) | Registro de decisões de arquitetura | técnica |
| [0002](0002-stack-tauri-rust-react.md) | Stack: Tauri 2, Rust e React com TypeScript | dono |
| [0003](0003-plataformas-windows-linux-wsl.md) | Plataformas: Windows primeiro, Linux depois, desenvolvimento em WSL2 (substituída pela 0048) | dono + técnica |
| [0004](0004-uso-privado-e-licencas.md) | Uso privado e política de licenças de terceiros | dono |
| [0005](0005-versoes-e-loaders.md) | Versões do Minecraft e loaders suportados | dono |
| [0006](0006-integracao-hibrida-packwiz.md) | Integração híbrida com o packwiz | dono + técnica |
| [0007](0007-sidecar-packwiz.md) | packwiz como sidecar de commit fixado, chave da CurseForge em tempo de execução (patches: ver 0049) | dono + técnica |
| [0008](0008-fontes-de-mods.md) | Fontes de mods (busca: ver 0027) | dono |
| [0009](0009-exportacao-nativa-e-separacao.md) | Exportação nativa e separação entre projeto e instância | dono |
| [0010](0010-launcher-offline-motor-abstrato.md) | Launcher integrado, só offline, com motor abstrato | dono + técnica |
| [0011](0011-materializacao-propria.md) | Materialização do pack em Rust com conformidade ao packwiz-installer | técnica |
| [0012](0012-gestao-de-java.md) | Gestão de Java (escolha da versão: ver 0029) | técnica |
| [0013](0013-editor-de-configs.md) | Editor de configs com preservação de formato (JSON: ver 0054) | dono + técnica |
| [0014](0014-diagnostico-e-ia.md) | Diagnóstico determinístico e IA com consentimento (IA: ver 0030) | dono |
| [0015](0015-versionamento-sobre-git.md) | Versionamento simples sobre git embutido (GitHub: ver 0028) | dono + técnica |
| [0016](0016-interface-pt-br.md) | Interface só em português do Brasil | dono + técnica |
| [0017](0017-segredos-no-cofre.md) | Segredos no cofre de credenciais do sistema (substituída pela 0025) | dono |
| [0018](0018-contrato-tipado-e-erros.md) | Contrato tipado e modelo de erros | técnica |
| [0019](0019-concorrencia-e-cancelamento.md) | Concorrência, travas por pack e cancelamento | técnica |
| [0020](0020-bibliotecas-frontend.md) | Bibliotecas do frontend | técnica |
| [0021](0021-layout-em-disco.md) | Layout em disco e metadados do Warden | técnica |
| [0022](0022-testes-e-ci.md) | Estratégia de testes e CI | técnica |
| [0023](0023-registros-e-privacidade.md) | Registros e privacidade | técnica |
| [0024](0024-bibliotecas-rust.md) | Bibliotecas Rust principais (cofre: ver 0052; JSON: ver 0054) | técnica |
| [0025](0025-segredos-cofre-ou-env.md) | Segredos: cofre do sistema por padrão, arquivo .env opcional (substituída pela 0069) | dono |
| [0026](0026-estrutura-de-navegacao.md) | Estrutura de navegação do app (funções avançadas: ver 0036) | dono |
| [0027](0027-busca-combinada.md) | Busca de mods combinada (Modrinth + CurseForge) | dono |
| [0028](0028-publicacao-no-github.md) | Publicar versões no GitHub para distribuir o pack | dono |
| [0029](0029-java-mais-novo-que-funciona.md) | Java: o mais novo que funciona, com o motivo à vista | dono |
| [0030](0030-ia-com-ferramentas-e-conversas.md) | IA "médico" com ferramentas, conversas por pack e consentimento por conversa (modelo e resposta final: ver 0055) | dono |
| [0031](0031-busca-do-culpado.md) | Busca do culpado por rodadas (bisseção respeitando dependências) | dono + técnica |
| [0032](0032-servidor-local-sob-demanda.md) | Servidor local sob demanda e EULA do Minecraft | dono |
| [0033](0033-mods-iniciais-e-kits.md) | Mods iniciais (spark e Crash Assistant), ferramentas do jogador e kits de desempenho | dono |
| [0034](0034-analise-estatica-do-pack.md) | Análise estática do pack: raio-x de mixins, grafo e nota de saúde (implementação do raio-x: ver 0056) | técnica + dono |
| [0035](0035-importar-e-pacote-para-servidor.md) | Importar modpacks de outros apps e gerar o pacote para servidor | dono |
| [0036](0036-funcoes-avancadas-na-estrutura.md) | Funções avançadas encaixadas na estrutura aprovada | dono |
| [0037](0037-editor-de-scripts.md) | Editor de scripts KubeJS e CraftTweaker | dono + técnica |
| [0038](0038-monitor-de-desempenho.md) | Monitor de desempenho do jogo sem JDK | técnica |
| [0039](0039-warden-1-1-profissional.md) | Warden 1.1 "Profissional": versão nova e ganchos na v1 (hoje a 1.2: ADR-0071) | dono + técnica |
| [0040](0040-seguranca-dos-mods.md) | Checagem de segurança dos mods | dono + técnica |
| [0041](0041-lista-de-sinais-embutida.md) | Lista de sinais embutida e atualizada com o app | técnica |
| [0042](0042-manutencao-e-substitutos.md) | Manutenção dos mods e substitutos | dono |
| [0043](0043-travamento-de-jogador.md) | Analisar o travamento de um jogador | dono |
| [0044](0044-notas-e-grupos.md) | Notas e grupos em `.warden/mods.toml` | técnica |
| [0045](0045-funcoes-1-1-na-estrutura.md) | Funções da 1.1 encaixadas na estrutura aprovada (hoje a 1.2: ADR-0071) | dono |
| [0046](0046-itens-repetidos.md) | Itens repetidos: detecção estática e peso na saúde | dono + técnica |
| [0047](0047-desempenho-entre-versoes.md) | Desempenho entre versões | técnica |
| [0048](0048-desenvolvimento-no-windows.md) | Plataformas: Windows primeiro, desenvolvimento direto no Windows (substitui a 0003; isolamento: ver 0053) | dono + técnica |
| [0049](0049-copia-fixa-do-packwiz-e-patches.md) | Cópia fixa do packwiz com patches nossos para cada defeito encontrado (complementa a 0007) | dono + técnica |
| [0050](0050-instancia-pronta-para-o-prism.md) | Instância pronta para os jogadores no Prism Launcher | dono + técnica |
| [0051](0051-mods-so-da-curseforge-ao-publicar.md) | Mods só da CurseForge: aviso ao publicar; chave de aplicativo e fork em segundo plano | dono |
| [0052](0052-cofre-com-keyring-core.md) | Cofre do sistema com `keyring-core` 1.0 e persistência Local | técnica |
| [0053](0053-isolamento-do-app-de-desenvolvimento.md) | Isolamento do app de desenvolvimento: cofre de teste automático e identificador próprio (complementa a 0048) | técnica |
| [0054](0054-configs-json-com-jsonc-parser.md) | Configs JSON, JSONC e JSON5 com `jsonc-parser` 0.34 (complementa a 0013) | técnica |
| [0055](0055-ia-modelo-padrao-e-resposta-final.md) | IA: modelo padrão Flash-Lite e resposta final pela ferramenta `responder` (complementa a 0030; o modelo do Gemini mudou no complemento de 19/10/2026 da 0060) | técnica |
| [0056](0056-raio-x-de-mixins-implementacao-propria.md) | Raio-x de mixins com implementação própria (`cafebabe`) (complementa a 0034) | técnica |
| [0057](0057-motor-do-launcher-portablemc.md) | Motor do launcher: `portablemc` 5.0.5, com processo e linha de comando do Warden (complementa a 0010) | técnica |
| [0058](0058-patch-do-endereco-da-curseforge-no-packwiz.md) | Patch 0002 do packwiz: endereço da API da CurseForge trocável, só para testes (exceção à 0049) | técnica |
| [0059](0059-envio-da-publicacao-por-smart-http.md) | Envio da publicação pelo protocolo "smart HTTP" do git sobre a `warden-http` (complementa a 0015 e a 0028; proposta da V-03) | técnica |
| [0060](0060-ia-com-varios-provedores.md) | IA com vários provedores: Gemini (padrão), OpenAI e Claude, pela API oficial e com a chave do usuário (complementa a 0014, a 0030 e a 0055; complemento de 19/10/2026: o Gemini usa o Flash e troca para o Flash-Lite quando a cota diária acaba) | dono + técnica |
| [0061](0061-loader-estrito-ao-adicionar-atualizar-e-trocar-versao.md) | Loader estrito ao adicionar, atualizar e trocar versão: o mod tem de ser para o Minecraft e o loader do pack; Forge só no NeoForge 1.20.1 (complementa a 0006) | dono |
| [0062](0062-emenda-do-portablemc-java-sem-janela.md) | Emenda do portablemc: Java sem janela no Windows (complementa a 0057 e a 0049) | técnica |
| [0063](0063-o-warden-se-comporta-como-app.md) | O Warden se comporta como app, não como página: atalhos de navegador, menu de contexto, seleção e arrastar | técnica |
| [0064](0064-sensor-sculk-e-modo-por-pergunta.md) | Sensor Sculk: o nome (a IA se chama Sculk), a tela nova, "Procurar rápido" / "Procurar a fundo" a cada pergunta no lugar da escolha do modelo em Configurações (substitui em parte a 0055) e as medidas de desempenho para a IA | dono |
| [0067](0067-configs-pessoais-e-tres-origens.md) | Configs pessoais só neste computador (`options.txt` e outras) e a seção Configs com três origens: pack, teste e só neste computador (complementa a 0013; muda trechos da SPEC T12 e T15) | dono |
| [0068](0068-adicionar-lista-ou-cartoes-e-bibliotecas.md) | Adicionar: Lista ou Cartões (o app lembra o modo), filtros à direita, bibliotecas escondidas, o que já está no pack nas listas com o selo No pack e o diálogo Adicionar itens em árvore + detalhe (muda a SPEC T08/T09) | dono + técnica |
| [0069](0069-chaves-so-no-cofre-do-sistema.md) | Chaves só no cofre do sistema; sai o modo `.env`, com a migração das chaves ao abrir o app (substitui a 0025) | dono |
| [0070](0070-ordem-de-preferencia-dos-provedores.md) | Ordem de preferência dos provedores do Sculk (o 1º com chave funcionando abre as conversas novas) e Configurações com menu lateral (complementa a 0060) | dono |
| [0071](0071-renumeracao-das-versoes.md) | Renumeração: a 1.1 é o lote do relatório de bugs nº 1; o Warden "Profissional" vira 1.2 (renomeia a versão da 0039 a 0047, sem mudar o conteúdo delas) | dono |
| [0072](0072-portablemc-com-zip-9.md) | Emenda do portablemc: o motor lê os jars com o `zip` 9, só com `deflate`; saem o `zip` 6 e o `zstd` (complementa a 0057 e a 0062) | técnica |
| [0074](0074-espera-total-do-modelo-forte.md) | Uma pergunta espera o modelo forte do Gemini por até 3 minutos somando as rodadas; depois segue no mais leve (complementa a 0055 e a 0060) | técnica |
| [0075](0075-testes-longos-por-necessidade.md) | Os testes longos rodam por necessidade: rede toda semana, E2E e conformidade só com código novo, completo antes de publicar (muda a D9 e parte da 0022) | dono |
| [0076](0076-compilacao-do-linux-na-vps.md) | O check do Linux (compilação e conferências) roda na VPS do dono; todos os testes, as chaves e o Windows ficam no GitHub (muda parte da 0022) | dono |
| [0077](0077-publicar-o-instalador-da-ci.md) | A Release e a pré-versão publicam o instalador que a CI do `main` já testou, sem repetir o Windows (muda parte da 0075) | dono |
| [0078](0078-a-rede-nunca-segura-a-trava-do-pack.md) | A rede nunca segura a trava do pack: ler com a trava, consultar sem ela, reler e gravar; um detector acusa quem desobedece no desenvolvimento e nos testes (complementa a 0019) | técnica |
| [0081](0081-limpeza-usa-a-lixeira.md) | O "Limpar" da higiene manda para a Lixeira do sistema o que o ponto de segurança não guarda e nunca apaga de vez; o Remover faz o mesmo com o arquivo que a pessoa colocou e que nenhuma versão salva guarda como está | técnica |
| [0084](0084-tolerancia-de-versao-do-loader.md) | A análise das versões segue a tolerância do próprio loader (`VersionSupportMatrix`) | técnica |
| [0090](0090-modelo-forte-que-nao-atende.md) | Sobrecarga ou limite por minuto que continua no modelo forte do Gemini segue no mais leve, e as novas tentativas param nos 3 minutos (complementa a 0074) | técnica |
| [0091](0091-ignorar-pelo-cartao-da-saude.md) | Ignorar pelo cartão Saúde do pack o que tirou pontos, inclusive "sem versão nova"; erros só na lista de achados (complementa a 0034) | dono + técnica |
| [0100](0100-teto-de-tokens-por-pergunta.md) | O teto de tokens do Sculk conta de novo a cada pergunta, e a resposta guarda qual limite foi atingido (complementa a 0055 e a 0060) | dono |
| [0110](0110-instalacao-do-motor-com-prazo.md) | A instalação do motor sempre termina: limites de rede, 10 minutos por processor do Forge e JSON do loader gravado por inteiro; o Java do jogo e dos instaladores não herda `_JAVA_OPTIONS` (complementa a 0057, a 0062 e a 0140) | técnica |
| [0120](0120-o-que-recriar-a-instancia-guarda.md) | "Recriar instância de teste" guarda sempre o histórico e a escolha dos opcionais e, com os mundos mantidos, também o do teste com servidor | dono |
| [0121](0121-java-se-atualiza-em-segundo-plano.md) | O Java instalado se atualiza sozinho em segundo plano, no intervalo de Configurações: o teste não espera, e o antigo sai na próxima abertura (complementa a 0029) | técnica |
| [0122](0122-fechar-espera-a-gravacao.md) | Fechar o Warden espera a gravação em curso num pack e, a cada 30 segundos, pergunta se é para fechar mesmo assim | técnica |
| [0130](0130-projetos-vencidos-do-modrinth.md) | Projetos vencidos do cache do Modrinth são renovados à parte: quem pediu espera no máximo 1 segundo | técnica |
| [0140](0140-download-do-motor-com-nome-provisorio.md) | Emenda do portablemc: o download grava em `.part` e só o arquivo inteiro ganha o nome final; biblioteca truncada de antes é baixada de novo (complementa a 0057 e a 0062) | técnica |
| [0150](0150-aviso-durante-a-primeira-leitura.md) | Aviso de mudança que chega durante a primeira leitura de uma tela é repetido quando ela termina (`WardenQueryClient`) | técnica |
| [0151](0151-janela-do-crash-assistant-no-teste.md) | Em "Testar como o jogador recebe", o jogo que trava deixa aberta a janela do Crash Assistant; o teste termina quando ela fecha ou com Parar jogo (complementa a 0033) | dono |
| [0160](0160-menu-e-cabecalho-enxutos.md) | Menu do pack em uma linha por seção, com a descrição na dica, e cabeçalho de página em uma faixa só | dono |
| [0170](0170-meus-packs-na-largura-toda.md) | Meus packs na largura toda da janela, nome do pack em Manrope, situação em selos e o pack que não abre numa linha só (muda, nesta tela, a D38) | dono |
| [0171](0171-configs-pessoais-antes-do-primeiro-teste.md) | Enquanto não há teste local, "Do pack" mostra também as configs pessoais guardadas, e deixar de ser pessoal nunca apaga o único exemplar (complementa a 0067) | dono |
| [0172](0172-tirar-do-pack-pela-arvore-das-configs.md) | Configs: menu na árvore para trazer para o pack e tirar do pack, por arquivo, pasta e grupo; o que sai do pack continua no teste local (complementa a 0067) | dono |
| [0180](0180-tela-do-sensor-sculk-com-menu-aberto.md) | Sensor Sculk com o menu do pack aberto, cabeçalho de tela com Nova conversa e colunas pela largura da tela (muda o item 2 da 0064) | dono |
| [0190](0190-cache-de-compilacao-so-da-main.md) | Só a `main` grava o cache de compilação da CI, e um número único renova todos (complementa a 0022) | técnica |
| [0191](0191-ferramentas-do-cargo-prontas.md) | O `cargo xtask setup` baixa prontas as ferramentas do cargo, com versão e SHA-256 fixados, no lugar de compilar | técnica |
| [0198](0198-e2e-do-linux-em-fatias.md) | O E2E do Linux roda em 3 máquinas, cada uma com uma fatia seguida da lista de arquivos; quem depende de outro arquivo fica na mesma fatia | técnica |
| [0200](0200-tela-de-mods-numa-linha-e-compacta.md) | Mods com os filtros e Ver como numa linha só, colunas fixas e linhas de 48 px, pela largura da seção | dono |
| [0201](0201-menu-do-pack-sempre-aberto-e-loja-de-mods.md) | Menu do pack sempre aberto e a entrada "Loja de mods" (muda a N6 da 0036 e o menu recolhido da 0160) | dono |
| [0202](0202-localizar-pasta-sem-identificador.md) | "Localizar…" aceita pelo nome a pasta sem identificador, e a cópia aberta só para leitura pelo identificador do original (`folderId`) | técnica |
| [0300](0300-formato-e-limites-da-lista-de-sinais.md) | Formato da lista de sinais, leitura das classes com o `cafebabe` protegido, os dois níveis sempre guardados e jars sintéticos fora do repositório | técnica |
| [0301](0301-ler-o-jar-como-o-java-le.md) | Ler o jar como o Java lê: leitores próprios do zip e das instruções, orçamento de trabalho por jar e leitura incompleta separada de "nada encontrado" (substitui parte da 0300) | técnica |
| [0335](0335-mundos-e-dados-do-jogo-fora-da-versao.md) | Mundos e outros dados do jogo (`saves/`, `screenshots/`, `logs/`, `crash-reports/`) só entram no pack quando ele já os distribui ou o `.gitignore` os libera | técnica |
| [0345](0345-excecao-temporaria-do-aviso-do-zbus.md) | Exceção temporária do `cargo deny` para o aviso do `zbus` (só no Linux, que não é distribuído) | técnica |

A numeração tem lacunas de propósito: na revisão de dezembro de 2026, cada frente de trabalho recebeu uma faixa de números, e número publicado não muda.

As decisões do dono estão em [SPEC §10](../SPEC.md#10-decisões-do-dono). A escolha do motor do launcher (spike S1) está na ADR-0057.
