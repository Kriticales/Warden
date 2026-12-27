<!-- gerado por gera-pendentes.py -->

# Se uma config não pôde ser salva, o Warden sempre avisa

- **Pacote:** `configs-gravacao-avisada`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `configs-pessoal-so-no-que-da-para-desfazer` (já entrou), `packs-apagar-sem-prometer-lixeira` (já entrou)
- **Vem antes de:** [`configs-aparencia`](configs-aparencia.md), [`configs-tela`](configs-tela.md), [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/configs/components/ConfigEditor.tsx`: pb-55: No catch de doWrite, se o editor está escondido (section.current?.closest("[hidden]")), mostrar um toast de erro fixo (persistent) com a frase do…
- `apps/desktop/src/features/pack-editor/PackEditor.test.tsx`: pb-55: teste: Em PackEditor.test.tsx, bloco acab-30: config_write devolvendo erro com o pack ilegível, fechar e salvar; hoje nenhum texto de erro aparece…; pb-57: teste: É o próprio teste. Se falhar com o código de agora, há um defeito novo a consertar.
- `apps/desktop/src/i18n/pt-BR/configs.ts`: pb-55: só as frases deste achado
- `apps/desktop/src/features/configs/api.ts`: pb-56: Só em useConfigWrite. Com gravação certa, origem pack e saved.changed: o evento já invalidou a área toda; a mutation deve só juntar-se à leitura das…
- `apps/desktop/src/features/configs/places/api.ts`: pb-56: Só em useConfigWrite. Com gravação certa, origem pack e saved.changed: o evento já invalidou a área toda; a mutation deve só juntar-se à leitura das…
- `apps/desktop/src/features/configs/ConfigsPage.test.tsx`: pb-56: teste: Vitest: contar as chamadas de config_overview ao salvar no pack, com o pack-changed antes e depois da resposta: 1 leitura nova (hoje 2).…

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O aviso só aparece quando o editor está escondido; com ele à vista, nada muda. O último achado é um teste que pode revelar defeito: se revelar, conserte se couber na posse, senão relate. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/configs/api.ts:7 e places/api.ts:11: não há releitura a mais ao voltar para a janela.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): ConfigEditor.tsx antes de configs-aparencia, configs-tela; PackEditor.test.tsx depois de packs-apagar-sem-prometer-lixeira e antes de teste-minecraft-fora-da-tabela; configs.ts depois de configs-pessoal-so-no-que-da-para-desfazer e antes de configs-tela; places/api.ts depois de configs-pessoal-so-no-que-da-para-desfazer e antes de configs-tela; ConfigsPage.test.tsx depois de configs-pessoal-so-no-que-da-para-desfazer e antes de configs-tela.

## Achados

### pb-55: Com o pack fora do ar, a falha ao salvar uma config fica escondida

- **Gravidade:** média · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/components/ConfigEditor.tsx:313-340 e 477-480; apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:97`
- **Também em:** `apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:97`

**Resumo.** Se a pasta do pack fica inacessível e uma config não consegue ser salva, o erro aparece numa parte escondida da tela e você acha que salvou.

**O defeito.** Com o pack fora do ar, a falha ao salvar uma config fica escondida. Onde: apps/desktop/src/features/configs/components/ConfigEditor.tsx:313-340 e 477-480; apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:97. Avisos do pacote: O aviso só aparece quando o editor está escondido; com ele à vista, nada muda. O último achado é um teste que pode revelar defeito: se revelar, conserte se couber na posse, senão relate. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/configs/api.ts:7 e places/api.ts:11: não há releitura a mais ao voltar para a janela.

**Quando acontece.** A pessoa digita numa config, o pack.toml fica ilegível e o aviso cobre a tela. Ela fecha a janela e escolhe salvar: a pergunta some, a janela continua aberta e nada diz por quê. O texto não se perde.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li doWrite (ConfigEditor.tsx:313-340): o catch só fecha o diálogo e devolve false. Que o editor esteja escondido nesse momento é leitura do levantamento. | LEVANTAMENTO: Sim, por leitura: o catch de doWrite não avisa nada, e o erro só é desenhado dentro do editor, que está sob hidden. Que a gravação falhe com o pack.toml ilegível é inferência (ela passa pelo refresh do packwiz).

**Plano de conserto.** No catch de doWrite, se o editor está escondido (section.current?.closest("[hidden]")), mostrar um toast de erro fixo (persistent) com a frase do erro. Com o editor à vista, nada muda.

**Teste que deve falhar antes do conserto.** Em PackEditor.test.tsx, bloco acab-30: config_write devolvendo erro com o pack ilegível, fechar e salvar; hoje nenhum texto de erro aparece fora da parte escondida.

**Risco do conserto.** Baixo. Não mostrar o erro duas vezes quando o editor está à vista.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-3 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:308,316 (acab-pack-ilegivel-guarda-texto))

### pb-56: Salvar uma config do pack faz a lista de Configs ser lida duas vezes

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/api.ts:76-101`

**Resumo.** Ao salvar uma config do pack, a lista de configs é lida duas vezes à toa.

**O defeito.** Salvar uma config do pack faz a lista de Configs ser lida duas vezes. Onde: apps/desktop/src/features/configs/api.ts:76-101. Avisos do pacote: O aviso só aparece quando o editor está escondido; com ele à vista, nada muda. O último achado é um teste que pode revelar defeito: se revelar, conserte se couber na posse, senão relate. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/configs/api.ts:7 e places/api.ts:11: não há releitura a mais ao voltar para a janela.

**Quando acontece.** Pack grande já testado: Salvar uma config compara todas as configs do pack com as do teste duas vezes seguidas; a primeira leitura é descartada pela interface, mas o Rust a termina.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: config_write emite pack-changed (commands/configs.rs:116-118) e useConfigWrite invalida configsKeys.all sem juntar-se à leitura em andamento. A tela não espera (waitForInvalidation: false, commit d7c374d5), mas o trabalho em disco dobra. | Outra fonte (registro-33): Lido: config_write emite pack-changed (configs.rs:116) e a mutation invalida configsKeys.all sem cancelRefetch falso. Correção ao registro: a lista da tela é placesKeys.overview (places/api.ts:26, config_overview), não configsKeys.tree. | Outra fonte (s2-96): Vale (apps/desktop/src/features/configs/api.ts:87), mas a tela não espera e o resultado sai certo: é só trabalho repetido em segundo plano. O plano pronto está na fonte, se outro item mexer no arquivo.

**Plano de conserto.** Só em useConfigWrite. Com gravação certa, origem pack e saved.changed: o evento já invalidou a área toda; a mutation deve só juntar-se à leitura das LISTAS (config_tree e a lista juntada placesKeys.overview, que é a que a tela usa) com cancelRefetch: false. Erro, instância e gravação sem mudança: invalidação comum de hoje. O arquivo aberto (configsKeys.file) nunca entra com cancelRefetch: false no sucesso, porque poderia voltar com o texto de antes. announcedKeys de lib/ipc/query.ts:49 é fixo por mutation e não olha origem nem changed: decidir em onSettled. A sugestão da nota cita só configsKeys.tree; a tela de hoje lê config_overview, que precisa entrar.

**Teste que deve falhar antes do conserto.** Vitest: contar as chamadas de config_overview ao salvar no pack, com o pack-changed antes e depois da resposta: 1 leitura nova (hoje 2). Proteções: na instância e sem mudança continua relendo uma vez; o arquivo aberto fica com o texto novo.

**Risco do conserto.** Se o evento não chegar, a lista ficaria velha: por isso a mutation ainda invalida, só sem cancelar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-11 (para-depois.md:226); registro-33 (docs/revisoes/2026-12-revisao-completa.md:228); s2-96 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:911,915,923)

### pb-57: Teste do pack ilegível diz que nada se relê, mas a lista de configs responde

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/pack-editor/PackEditor.test.tsx:283-300`

**Resumo.** Um teste automático diz provar uma situação que não chega a criar.

**O defeito.** Teste do pack ilegível diz que nada se relê, mas a lista de configs responde. Onde: apps/desktop/src/features/pack-editor/PackEditor.test.tsx:283-300. Avisos do pacote: O aviso só aparece quando o editor está escondido; com ele à vista, nada muda. O último achado é um teste que pode revelar defeito: se revelar, conserte se couber na posse, senão relate. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/configs/api.ts:7 e places/api.ts:11: não há releitura a mais ao voltar para a janela.

**Quando acontece.** Se a tela perder o texto quando a lista também falha, ou quando a pasta some, nenhum teste avisa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: config_tree sempre dá certo, e o texto digitado com a pasta sumida não tem caso.

**Plano de conserto.** Fazer config_tree falhar enquanto o pack está quebrado e acrescentar o caso com status folderMissing.

**Teste que deve falhar antes do conserto.** É o próprio teste. Se falhar com o código de agora, há um defeito novo a consertar.

**Risco do conserto.** Pode revelar defeito.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-31 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:312 (acab-pack-ilegivel-guarda-texto))
