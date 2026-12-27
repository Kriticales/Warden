<!-- gerado por gera-pendentes.py -->

# Abrir e criar pack explicam o erro certo e não somem com avisos importantes

- **Pacote:** `abrir-e-criar-pack`
- **Gravidade mais alta:** baixa · **Achados:** 6 (gravidade: 6 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou), [`ia-proposta-avisa-beta-e-lixeira`](ia-proposta-avisa-beta-e-lixeira.md) (pendente), `packs-apagar-sem-prometer-lixeira` (já entrou), `arquivos-copia-que-nao-voltou` (já entrou), [`adicionar-arquivo-e-loja`](adicionar-arquivo-e-loja.md) (pendente), [`publicar-e-servidor-textos`](publicar-e-servidor-textos.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/packs/components/OpenPackDialog.tsx`: pb-111: Mandar no erro INVALID_PACK qual arquivo falhou (parâmetro, sem código novo). A tela usa o texto da pasta errada só quando falta o pack.toml; nos…; pb-112: Passar persistent: true nesse aviso, opção que já existe.; pb-114: Uma função comum que recebe os achados e o que saiu: se só saíram atalhos, dizer que o atalho saiu e que a pasta para onde ele apontava ficou como…
- `apps/desktop/src/features/packs/components/OpenPackDialog.test.tsx`: pb-111: teste: Em OpenPackDialog.test.tsx: INVALID_PACK por .packwizignore não mostra "sem pack.toml".; pb-112: teste: Com o relógio falso, avançar 10 s: hoje o aviso some.; pb-114: teste: Teste da função e um em OpenPackDialog.test.tsx com achado de causa symlink: hoje o aviso cita a Lixeira.; pb-116: teste: Atrasar o carregamento da página em 6 s: falha antes e passa depois.
- `crates/warden-project/src/open.rs`: pb-111: teste: Em open.rs: o parâmetro vem com o nome do arquivo.
- `apps/desktop/src/i18n/pt-BR/packs.ts`: pb-111: só as frases deste achado; pb-114: só as frases deste achado
- `apps/desktop/src/features/packs/create/initial-mods/model.ts`: pb-113: Tirar do pedido e do resumo as ferramentas que não podem ser escolhidas, sem apagar a preferência da pessoa.
- `apps/desktop/src/features/packs/lib/hygiene.ts`: pb-114: Uma função comum que recebe os achados e o que saiu: se só saíram atalhos, dizer que o atalho saiu e que a pasta para onde ele apontava ficou como…
- `apps/desktop/src/features/packs/components/HygieneCleanupDialog.tsx`: pb-114: Uma função comum que recebe os achados e o que saiu: se só saíram atalhos, dizer que o atalho saiu e que a pasta para onde ele apontava ficou como…
- `apps/desktop/src/features/github/PublishHost.tsx`: pb-114: Uma função comum que recebe os achados e o que saiu: se só saíram atalhos, dizer que o atalho saiu e que a pasta para onde ele apontava ficou como…
- `apps/desktop/src/i18n/pt-BR/publicar.ts`: pb-114: só as frases deste achado
- `apps/desktop/src/lib/ipc/errors.ts`: pb-115: Levar a frase do ApplyError (DependenciesDialog.tsx:232) para appErrorMessage em lib/ipc/errors.ts, usada pelas três telas.
- `apps/desktop/src/i18n/errors/project.ts`: pb-115: só as frases deste achado
- `apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx`: pb-115: Levar a frase do ApplyError (DependenciesDialog.tsx:232) para appErrorMessage em lib/ipc/errors.ts, usada pelas três telas.
- `apps/desktop/src/features/packs/components/CreatePackWizard.tsx`: pb-115: Levar a frase do ApplyError (DependenciesDialog.tsx:232) para appErrorMessage em lib/ipc/errors.ts, usada pelas três telas.
- `apps/desktop/src/features/add/dependencies/DependenciesDialog.tsx`: só para passar a usar a função comum
- `apps/desktop/src/lib/ipc/errors.test.ts`: caso novo
- `apps/desktop/src/features/packs/components/create/SummaryStep.tsx`: só o comentário da linha 31
- `apps/desktop/src/features/packs/create/initial-mods/model.test.ts`: pb-113: o caso do pedido sem a ferramenta indisponível

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): OpenPackDialog.tsx depois de app-abre-e-limpa-sobras; OpenPackDialog.test.tsx depois de app-abre-e-limpa-sobras; open.rs depois de app-abre-e-limpa-sobras; packs.ts depois de app-abre-e-limpa-sobras, packs-apagar-sem-prometer-lixeira; initial-mods/model.ts depois de app-abre-e-limpa-sobras; hygiene.ts depois de app-abre-e-limpa-sobras; HygieneCleanupDialog.tsx depois de app-abre-e-limpa-sobras; publicar.ts depois de publicar-e-servidor-textos; ApplyDialog.tsx depois de ia-proposta-avisa-beta-e-lixeira; CreatePackWizard.tsx depois de app-abre-e-limpa-sobras; DependenciesDialog.tsx depois de adicionar-arquivo-e-loja; SummaryStep.tsx depois de app-abre-e-limpa-sobras; model.test.ts depois de app-abre-e-limpa-sobras.

## Achados

### pb-111: Pack com .packwizignore em codificação errada aparece como pasta sem pack.toml

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/components/OpenPackDialog.tsx:251-257; crates/warden-project/src/open.rs:129,243; apps/desktop/src/i18n/pt-BR/packs.ts:228-230`
- **Também em:** `crates/warden-project/src/open.rs:129,243`, `apps/desktop/src/i18n/pt-BR/packs.ts:228-230`

**Resumo.** Um pack com um arquivo de regras em formato errado aparece como "pasta sem pack.toml".

**O defeito.** Pack com .packwizignore em codificação errada aparece como pasta sem pack.toml. Onde: apps/desktop/src/features/packs/components/OpenPackDialog.tsx:251-257; crates/warden-project/src/open.rs:129,243; apps/desktop/src/i18n/pt-BR/packs.ts:228-230. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** A pessoa salvou o .packwizignore em UTF-16 pelo Bloco de Notas. Ao abrir o pack, o Warden manda escolher a pasta que contém o pack.toml, e ela já escolheu a certa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Mandar no erro INVALID_PACK qual arquivo falhou (parâmetro, sem código novo). A tela usa o texto da pasta errada só quando falta o pack.toml; nos outros casos mostra a frase do erro, que cita o arquivo.

**Teste que deve falhar antes do conserto.** Em OpenPackDialog.test.tsx: INVALID_PACK por .packwizignore não mostra "sem pack.toml". Hoje mostra. Em open.rs: o parâmetro vem com o nome do arquivo.

**Risco do conserto.** app-abre-e-limpa-sobras também mexe em open.rs: fazer depois. Nenhum desenho novo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-66 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1860-1861)

### pb-112: O aviso de pack que mudou de lugar some em 6 segundos

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/components/OpenPackDialog.tsx:128; apps/desktop/src/i18n/pt-BR/packs.ts:274-275`
- **Também em:** `apps/desktop/src/i18n/pt-BR/packs.ts:274-275`

**Resumo.** O aviso de que um pack mudou de lugar some em 6 segundos.

**O defeito.** O aviso de pack que mudou de lugar some em 6 segundos. Onde: apps/desktop/src/features/packs/components/OpenPackDialog.tsx:128; apps/desktop/src/i18n/pt-BR/packs.ts:274-275. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** A pessoa não termina de ler que a pasta nova continua ligada ao mesmo repositório do GitHub.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: o texto tem cerca de 40 palavras e o aviso não é fixo.

**Plano de conserto.** Passar persistent: true nesse aviso, opção que já existe.

**Teste que deve falhar antes do conserto.** Com o relógio falso, avançar 10 s: hoje o aviso some.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-33 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:364,371 (acab-pequenos-da-revisao-final))

### pb-113: Mod inicial indisponível continua no pedido e derruba os outros

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/create/initial-mods/model.ts:50-53,104-118`

**Resumo.** Se um dos mods iniciais não está disponível, os outros também não entram.

**O defeito.** Mod inicial indisponível continua no pedido e derruba os outros. Onde: apps/desktop/src/features/packs/create/initial-mods/model.ts:50-53,104-118. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** O spark fica marcado e a CurseForge cai antes de criar o pack. A tela o mostra desmarcado, mas ele segue no pedido, e nenhum mod inicial entra.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Tirar do pedido e do resumo as ferramentas que não podem ser escolhidas, sem apagar a preferência da pessoa.

**Teste que deve falhar antes do conserto.** Em model.test.ts: escolha com spark e oferta com sourceUnavailable: o pedido sai sem ele. Hoje sai com ele.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-121 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2035-2036)

### pb-114: Depois de limpar só um atalho, o app manda recuperá-lo no Histórico ou na Lixeira

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/components/HygieneCleanupDialog.tsx:112-115; apps/desktop/src/features/packs/components/OpenPackDialog.tsx:98-106; apps/desktop/src/features/github/PublishHost.tsx:669-674`
- **Também em:** `apps/desktop/src/features/packs/components/OpenPackDialog.tsx:98-106`, `apps/desktop/src/features/github/PublishHost.tsx:669-674`

**Resumo.** Depois de limpar só um atalho, o app manda procurá-lo no Histórico ou na Lixeira, onde ele não está.

**O defeito.** Depois de limpar só um atalho, o app manda recuperá-lo no Histórico ou na Lixeira. Onde: apps/desktop/src/features/packs/components/HygieneCleanupDialog.tsx:112-115; apps/desktop/src/features/packs/components/OpenPackDialog.tsx:98-106; apps/desktop/src/features/github/PublishHost.tsx:669-674. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** A pessoa limpa um atalho, se arrepende e procura nos dois lugares indicados; ele não está em nenhum.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: as três telas usam sempre a mesma frase, e o atalho é só desligado (crates/warden-project/src/hygiene.rs:360-375).

**Plano de conserto.** Uma função comum que recebe os achados e o que saiu: se só saíram atalhos, dizer que o atalho saiu e que a pasta para onde ele apontava ficou como estava; se houve de tudo, a frase de hoje mais essa.

**Teste que deve falhar antes do conserto.** Teste da função e um em OpenPackDialog.test.tsx com achado de causa symlink: hoje o aviso cita a Lixeira.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-21 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:226 (acab-higiene-links-e-indice))

### pb-115: Recusa por .packwizignore aparece com frase genérica na proposta da IA e nos mods iniciais

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx:102; apps/desktop/src/features/packs/components/CreatePackWizard.tsx:314`
- **Também em:** `apps/desktop/src/features/packs/components/CreatePackWizard.tsx:314`

**Resumo.** Quando as regras do pack recusam um arquivo, a proposta da IA e os mods iniciais mostram um erro genérico.

**O defeito.** Recusa por .packwizignore aparece com frase genérica na proposta da IA e nos mods iniciais. Onde: apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx:102; apps/desktop/src/features/packs/components/CreatePackWizard.tsx:314. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** A IA propõe um mod cujo destino o pack ignora; o usuário lê "Confira os dados informados para o pack.", sem saber o motivo. Em Adicionar a frase é a certa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Levar as frases do ApplyError (DependenciesDialog.tsx:232), a de "ignored" e a de "indexInSubfolder" que o pb-117 criou, para appErrorMessage em lib/ipc/errors.ts, usada pelas três telas.

**Teste que deve falhar antes do conserto.** Teste das duas telas com INVALID_INPUT e motivo ignored, e com indexInSubfolder; hoje mostram a genérica.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-31 (&lt;registros da revisão&gt;/para-depois.md:141); s4-100 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1964-1965,1970)

### pb-116: Teste CA-T04-01 da tela Abrir pack pode estourar o prazo em máquina lenta

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/components/OpenPackDialog.test.tsx:95-105; prazo comum em apps/desktop/src/test/setup.ts:17`
- **Também em:** `prazo comum em apps/desktop/src/test/setup.ts:17`

**Resumo.** Um teste automático da tela Abrir pack pode reprovar à toa em computador lento.

**O defeito.** Teste CA-T04-01 da tela Abrir pack pode estourar o prazo em máquina lenta. Onde: apps/desktop/src/features/packs/components/OpenPackDialog.test.tsx:95-105; prazo comum em apps/desktop/src/test/setup.ts:17. Avisos do pacote: Vários achados são de texto: sem desenho novo. Em ApplyDialog.tsx mude só o uso da frase de erro (a onda3 mexe no resto dele antes). Na frase das recusas, leve também o motivo indexInSubfolder, que adicionar-arquivo-e-loja criou. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/packs/components/create/SummaryStep.tsx:31: comentário velho.

**Quando acontece.** Máquina lenta: o carregamento da página passa de 5 s e o teste reprova sem defeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: a espera do título usa os 5 s comuns e é o primeiro teste a carregar a página do pack. Passou na CI da 1.1.3; falhou uma vez aqui, pelo diário.

**Plano de conserto.** Dar 10 s só à espera desse título, como PackEditor.test.tsx já faz com o editor, ou carregar a página do pack antes dos testes do arquivo.

**Teste que deve falhar antes do conserto.** Atrasar o carregamento da página em 6 s: falha antes e passa depois.

**Risco do conserto.** Nenhum; a conferência continua a mesma.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-27 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:283,372 (acab-limpar-um-dialogo, acab-pequenos-da-revisao-final))
