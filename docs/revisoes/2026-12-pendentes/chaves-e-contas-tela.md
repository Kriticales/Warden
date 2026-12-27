<!-- gerado por gera-pendentes.py -->

# A chave que você está digitando não some por causa de um erro de leitura

- **Pacote:** `chaves-e-contas-tela`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/settings/pages/KeysPage.tsx`: pb-106: Trocar a página pelo erro só quando overview.data é undefined. Com dados, mostrar o ErrorPanel compacto acima e manter o detalhe montado.
- `apps/desktop/src/features/settings/pages/KeysPage.test.tsx`: pb-106: teste: KeysPage.test.tsx: digitar uma chave, fazer a releitura falhar, e o campo ainda tem o texto; hoje ele some.; pb-107: teste: Com o filtro por tipo tirado de propósito (sem commit), o teste ajustado tem de falhar; o de hoje pode passar.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Nunca ponha chave de verdade em teste.

## Achados

### pb-106: Chaves e contas: uma falha ao reler apaga a chave que a pessoa estava digitando

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/settings/pages/KeysPage.tsx:52-65`

**Resumo.** Em Chaves e contas, uma falha passageira ao reler a página apaga a chave que você estava digitando.

**O defeito.** Chaves e contas: uma falha ao reler apaga a chave que a pessoa estava digitando. Onde: apps/desktop/src/features/settings/pages/KeysPage.tsx:52-65. Avisos do pacote: Nunca ponha chave de verdade em teste.

**Quando acontece.** A pessoa cola uma chave nova e, antes de salvar, a lista é relida (volta para a janela ou testou outra chave) e o cofre do Windows falha naquela hora: o campo some com o que foi digitado.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: a página testa overview.isError antes de haver dados. No TanStack Query a releitura que falha deixa isError verdadeiro com os dados antigos ainda presentes, e o painel de erro substitui o detalhe com o campo.

**Plano de conserto.** Trocar a página pelo erro só quando overview.data é undefined. Com dados, mostrar o ErrorPanel compacto acima e manter o detalhe montado.

**Teste que deve falhar antes do conserto.** KeysPage.test.tsx: digitar uma chave, fazer a releitura falhar, e o campo ainda tem o texto; hoje ele some.

**Risco do conserto.** A situação mostrada pode ser a anterior: o aviso de erro precisa ficar à vista.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-32 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2860)

### pb-107: O teste "a chave de outro serviço não faz o Adicionar pedir de novo" pode passar com o defeito

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/settings/pages/KeysPage.test.tsx:370-390`

**Resumo.** Um teste automático dessa tela pode passar mesmo com o defeito.

**O defeito.** O teste "a chave de outro serviço não faz o Adicionar pedir de novo" pode passar com o defeito. Onde: apps/desktop/src/features/settings/pages/KeysPage.test.tsx:370-390. Avisos do pacote: Nunca ponha chave de verdade em teste.

**Quando acontece.** Alguém tira o filtro por tipo de chave: cada teste de chave passa a refazer a busca de Adicionar, e a CI continua verde.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: depois de testar a chave do GitHub, o teste espera "Funcionando" e confere stale() na hora. A marca de velho, se viesse, chegaria no fim da gravação, depois da conferência.

**Plano de conserto.** Antes de expect(stale()).toBe(false), esperar waitFor(() =&gt; queryClient.isMutating() === 0).

**Teste que deve falhar antes do conserto.** Com o filtro por tipo tirado de propósito (sem commit), o teste ajustado tem de falhar; o de hoje pode passar.

**Risco do conserto.** Nenhum: só teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-30 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2855)
