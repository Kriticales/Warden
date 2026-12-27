<!-- gerado por gera-pendentes.py -->

# Configs leva à opção clicada e mostra a comparação de agora

- **Pacote:** `configs-tela`
- **Gravidade mais alta:** baixa · **Achados:** 3 (gravidade: 3 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`configs-busca-nao-pisca`](configs-busca-nao-pisca.md) (pendente), `configs-pessoal-so-no-que-da-para-desfazer` (já entrou), [`configs-gravacao-avisada`](configs-gravacao-avisada.md) (pendente), [`configs-aparencia`](configs-aparencia.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/configs/ConfigsPage.tsx`: pb-152: Ligar a comparação também quando a vista é Comparar e o arquivo está nos dois lados, e decidir a tela pelo resultado dela, não por differs.; pb-153: onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a…; pb-154: Em ConfigsPage, ao lado do ramo das pessoais: vista pack e placed.place igual a test, sem alteração não salva: estado vazio igual ao da pessoal…
- `apps/desktop/src/features/configs/places/api.ts`: pb-152: Ligar a comparação também quando a vista é Comparar e o arquivo está nos dois lados, e decidir a tela pelo resultado dela, não por differs.
- `apps/desktop/src/features/configs/search/ConfigSearchResults.tsx`: pb-153: onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a…
- `apps/desktop/src/features/configs/components/ConfigEditor.tsx`: pb-153: onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a…
- `apps/desktop/src/features/configs/components/CodeEditor.tsx`: pb-153: onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a…
- `apps/desktop/src/features/configs/form/ConfigForm.tsx`: pb-153: onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a…
- `apps/desktop/src/features/configs/form/ConfigForm.test.tsx`: pb-153: teste: ConfigForm.test.tsx: dois campos na mesma linha e pedido com a chave do segundo; hoje o destacado é o primeiro.
- `apps/desktop/src/features/configs/search/ConfigSearch.test.tsx`: pb-153: teste: ConfigSearch.test.tsx: clicar no segundo resultado da mesma linha passa a chave dele.
- `apps/desktop/src/features/configs/ConfigsPage.test.tsx`: pb-154: teste: ConfigsPage.test.tsx: arquivo só do teste com origem=pack: não chama config_read do pack, não mostra erro, e o botão leva à vista Do teste…
- `apps/desktop/src/i18n/pt-BR/configs.ts`: pb-154: só as frases deste achado
- `apps/desktop/src/features/configs/places/CompareView.tsx`: só o que a comparação de agora pedir

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

A onda3 (configs-busca-nao-pisca) mexe antes em ConfigSearchResults.tsx: parta do que ela deixou. Mantenha a vista que a pessoa pediu. Textos novos só no bloco vazio.* de configs.ts; o botão "Ver no teste" já existe.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): ConfigsPage.tsx depois de configs-pessoal-so-no-que-da-para-desfazer; places/api.ts depois de configs-pessoal-so-no-que-da-para-desfazer, configs-gravacao-avisada; ConfigSearchResults.tsx depois de configs-busca-nao-pisca; ConfigEditor.tsx depois de configs-gravacao-avisada, configs-aparencia; ConfigForm.test.tsx depois de configs-aparencia; ConfigSearch.test.tsx depois de configs-busca-nao-pisca; ConfigsPage.test.tsx depois de configs-pessoal-so-no-que-da-para-desfazer, configs-gravacao-avisada; configs.ts depois de configs-pessoal-so-no-que-da-para-desfazer, configs-gravacao-avisada.

## Achados

### pb-152: Comparar aberto num script continua dizendo "iguais" depois de o arquivo mudar no teste

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/ConfigsPage.tsx:188-191 e 541-548`

**Resumo.** Comparar aberto num script continua dizendo "iguais" depois de o arquivo mudar no teste.

**O defeito.** Comparar aberto num script continua dizendo "iguais" depois de o arquivo mudar no teste. Onde: apps/desktop/src/features/configs/ConfigsPage.tsx:188-191 e 541-548. Avisos do pacote: A onda3 (configs-busca-nao-pisca) mexe antes em ConfigSearchResults.tsx: parta do que ela deixou. Mantenha a vista que a pessoa pediu. Textos novos só no bloco vazio.* de configs.ts; o botão "Ver no teste" já existe.

**Quando acontece.** Comparar aberto num script igual dos dois lados; a pessoa edita o script na instância e volta com Alt+Tab: a tela segue dizendo que são iguais.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: compareWanted exige placed.differs, que vem da lista; a lista não é relida no Alt+Tab, e o vigia da instância não cobre kubejs/ nem scripts/ (apps/desktop/src-tauri/src/commands/configs_search.rs:210-215).

**Plano de conserto.** Ligar a comparação também quando a vista é Comparar e o arquivo está nos dois lados, e decidir a tela pelo resultado dela, não por differs.

**Teste que deve falhar antes do conserto.** Em ConfigsPage ou places: vista Comparar com differs falso; o simulado passa a devolver diferença; o evento focus mostra a diferença. Hoje não mostra.

**Risco do conserto.** Uma leitura de dois arquivos a mais por volta, só na vista Comparar. config_compare pega a leitura do pack como hoje.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-124 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2667); pdA-28 (&lt;registros da revisão&gt;/para-depois.md:40)

### pb-153: Buscar em todas as configs leva à primeira chave da linha, e não à chave clicada

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/form/ConfigForm.tsx:314-321 e 442; apps/desktop/src/features/configs/ConfigsPage.tsx:707-719`
- **Também em:** `apps/desktop/src/features/configs/ConfigsPage.tsx:707-719`

**Resumo.** Clicar num resultado da busca de configs leva à primeira opção da linha, e não à que você clicou.

**O defeito.** Buscar em todas as configs leva à primeira chave da linha, e não à chave clicada. Onde: apps/desktop/src/features/configs/form/ConfigForm.tsx:314-321 e 442; apps/desktop/src/features/configs/ConfigsPage.tsx:707-719. Avisos do pacote: A onda3 (configs-busca-nao-pisca) mexe antes em ConfigSearchResults.tsx: parta do que ela deixou. Mantenha a vista que a pessoa pediu. Textos novos só no bloco vazio.* de configs.ts; o botão "Ver no teste" já existe.

**Quando acontece.** Um JSON gravado numa linha só, ou uma tabela TOML em linha: a pessoa procura "spawnRate", clica no resultado e o Formulário para na primeira opção do arquivo, que não é a procurada. A SPEC T12 promete abrir "já na chave".

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o pedido só leva a linha (asked.line) e itemAtLine escolhe o primeiro campo dela. O resultado da busca já traz a chave (ConfigSearchHit.key) e a própria tela sabe que uma linha pode ter várias (hitKey em ConfigSearchResults.tsx).

**Plano de conserto.** onOpen da busca passa também o texto da chave (as partes de hit.key juntas). ConfigsPage guarda a chave no pedido asked, junto da linha, sem mudar a URL: Voltar e links seguem pela linha. LineRequest ganha key opcional. ConfigForm: entre os itens daquela linha, preferir o de key igual; sem igual, vale itemAtLine como hoje. No modo Texto, pôr o cursor na primeira ocorrência do último pedaço da chave dentro da linha.

**Teste que deve falhar antes do conserto.** ConfigForm.test.tsx: dois campos na mesma linha e pedido com a chave do segundo; hoje o destacado é o primeiro. ConfigSearch.test.tsx: clicar no segundo resultado da mesma linha passa a chave dele.

**Risco do conserto.** O nome da chave da busca tem de ter o mesmo formato do item do formulário (caminho com pontos): conferir com chave que contém ponto. Clicar em dois resultados da mesma linha é um pedido novo cada um.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-16 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2783)

### pb-154: Arquivo que está só no teste, aberto na vista "Do pack" pelo endereço, mostra erro de leitura

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/ConfigsPage.tsx:183-187 e 571-600; apps/desktop/src/features/configs/places/model.ts:77-80`
- **Também em:** `apps/desktop/src/features/configs/places/model.ts:77-80`

**Resumo.** Um arquivo que está só no teste mostra erro de leitura quando é aberto na vista "Do pack".

**O defeito.** Arquivo que está só no teste, aberto na vista "Do pack" pelo endereço, mostra erro de leitura. Onde: apps/desktop/src/features/configs/ConfigsPage.tsx:183-187 e 571-600; apps/desktop/src/features/configs/places/model.ts:77-80. Avisos do pacote: A onda3 (configs-busca-nao-pisca) mexe antes em ConfigSearchResults.tsx: parta do que ela deixou. Mantenha a vista que a pessoa pediu. Textos novos só no bloco vazio.* de configs.ts; o botão "Ver no teste" já existe.

**Quando acontece.** Depois de Tirar do pack…, voltar pelo histórico de navegação ao endereço anterior (origem=pack com aquele arquivo), ou um link sem origem para um arquivo que só o teste tem: aparece "Não foi possível abrir", como se houvesse defeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: com a vista pack, editorOrigin devolve pack e config_read falha. O caso das pessoais já tem um estado próprio (linha 571); o de "Só no teste" não. | Outra fonte (s2-120): Vale, por leitura: useConfigFile (configs/api.ts:47; chamado em ConfigsPage.tsx:187, erro na 494) lê a origem pedida sem ver se o arquivo está nela. O caminho é a navegação de volta: abrir um arquivo do pack, tirá-lo do pack e voltar.

**Plano de conserto.** Em ConfigsPage, ao lado do ramo das pessoais: vista pack e placed.place igual a test, sem alteração não salva: estado vazio igual ao da pessoal ("está só no teste local") com o botão Ver no teste que já existe, e useConfigFile desligado nesse caso. Textos novos em vazio.*, sem tela nova.

**Teste que deve falhar antes do conserto.** ConfigsPage.test.tsx: arquivo só do teste com origem=pack: não chama config_read do pack, não mostra erro, e o botão leva à vista Do teste local. Hoje mostra o ErrorPanel.

**Risco do conserto.** Com alterações não salvas (held), manter o editor na tela.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-40 (para-depois.md:268); pdB-42 (&lt;registros da revisão&gt;/para-depois.md:160); s2-120 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:986); s6-8 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2739)
