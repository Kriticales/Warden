<!-- gerado por gera-pendentes.py -->

# Publicar e o pacote de servidor não afirmam o que não conferiram

- **Pacote:** `publicar-e-servidor-textos`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** [`export-resultado-ao-voltar`](export-resultado-ao-voltar.md) (pendente)
- **Vem antes de:** [`abrir-e-criar-pack`](abrir-e-criar-pack.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/export/server-pack/ServerPackPanel.tsx`: pb-67: Guardar a opção e a quantidade confirmadas; se a contagem mudar, desmarcar.
- `apps/desktop/src/features/export/server-pack/ServerPackPanel.test.tsx`: pb-67: teste: Em ServerPackPanel.test.tsx, confirmar com 1, reler com 5: a caixa deve estar desmarcada e Gerar bloqueado.
- `apps/desktop/src/i18n/pt-BR/publicar.ts`: pb-68: só as frases deste achado
- `apps/desktop/src/features/github/Publish.test.tsx`: pb-68: teste: Publish.test.tsx passa a esperar a frase nova.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

A onda3 (export-resultado-ao-voltar) mexe antes em ServerPackPanel.tsx: releia.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): ServerPackPanel.tsx depois de export-resultado-ao-voltar; ServerPackPanel.test.tsx depois de export-resultado-ao-voltar; publicar.ts antes de abrir-e-criar-pack.

## Achados

### pb-67: A confirmação de licença do pacote para servidor vale para arquivos que a pessoa não viu

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/export/server-pack/ServerPackPanel.tsx:88 e 126-128`

**Resumo.** A confirmação de licença do pacote de servidor continua marcada mesmo que apareçam arquivos que você não viu.

**O defeito.** A confirmação de licença do pacote para servidor vale para arquivos que a pessoa não viu. Onde: apps/desktop/src/features/export/server-pack/ServerPackPanel.tsx:88 e 126-128. Avisos do pacote: A onda3 (export-resultado-ao-voltar) mexe antes em ServerPackPanel.tsx: releia.

**Quando acontece.** A pessoa confirma com 1 arquivo, copia mais 4 para a pasta e volta à janela: a contagem sobe para 5 e a marca continua feita.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: só a opção é guardada, sem a quantidade.

**Plano de conserto.** Guardar a opção e a quantidade confirmadas; se a contagem mudar, desmarcar.

**Teste que deve falhar antes do conserto.** Em ServerPackPanel.test.tsx, confirmar com 1, reler com 5: a caixa deve estar desmarcada e Gerar bloqueado.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-25 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:192,199 (acab-dono-servidor-mods-pelo-link))

### pb-68: Publicar diz que a pasta de mundos continua no computador mesmo quando ela já saiu

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/i18n/pt-BR/publicar.ts:125-128; apps/desktop/src/features/github/PublishHost.tsx:683-690`
- **Também em:** `apps/desktop/src/features/github/PublishHost.tsx:683-690`

**Resumo.** Publicar diz que a pasta de mundos continua no computador mesmo quando ela já saiu.

**O defeito.** Publicar diz que a pasta de mundos continua no computador mesmo quando ela já saiu. Onde: apps/desktop/src/i18n/pt-BR/publicar.ts:125-128; apps/desktop/src/features/github/PublishHost.tsx:683-690. Avisos do pacote: A onda3 (export-resultado-ao-voltar) mexe antes em ServerPackPanel.tsx: releia.

**Quando acontece.** A pessoa limpa saves/ em Exportar, volta a Publicar sem salvar versão nova e clica em Limpar: lê que a pasta continua no computador, mas ela já foi para a Lixeira.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A lista vem da versão salva, não da pasta do pack.

**Plano de conserto.** Frase que não afirma o estado do disco: "O Warden não limpou a pasta {{pastas}} do seu computador. Salve uma versão nova e publique essa." e o plural.

**Teste que deve falhar antes do conserto.** Publish.test.tsx passa a esperar a frase nova.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-20 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:124,128 (acab-dono-limpar-mundos-desmarcados))
