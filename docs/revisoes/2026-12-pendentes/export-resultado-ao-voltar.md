<!-- gerado por gera-pendentes.py -->

# Voltar para Exportar mostra onde ficou o arquivo de uma exportação que terminou enquanto você estava em outra tela

- **Pacote:** `export-resultado-ao-voltar`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** nada
- **Vem antes de:** [`moldura-e-avisos`](moldura-e-avisos.md), [`publicar-e-servidor-textos`](publicar-e-servidor-textos.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/export/server-pack/store.ts`: a guarda dos resultados, por pack e formato (pode mudar de pasta dentro de features/export/)
- `apps/desktop/src/features/export/server-pack/api.ts`: quem guarda e quem avisa
- `apps/desktop/src/features/export/server-pack/ServerPackPanel.tsx`: o uso novo
- `apps/desktop/src/features/export/server-pack/ServerPackPanel.test.tsx`: os imports e o que mudar de nome
- `apps/desktop/src/features/export/components/ExportAction.tsx`: o resultado sai do useState
- `apps/desktop/src/features/export/formats/FormatAction.tsx`: idem
- `apps/desktop/src/features/export/formats/api.ts`: onde o resultado chega
- `apps/desktop/src/features/export/prism/PrismPanel.tsx`: idem
- `apps/desktop/src/features/export/prism/api.ts`: onde o resultado chega
- `apps/desktop/src/features/export/api.ts`: onde o resultado chega
- `apps/desktop/src/features/export/ExportPage.tsx`: a aba que abre quando há resultado não visto
- `apps/desktop/src/features/export/ExportPage.test.tsx`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só interface. O onSuccess passado ao mutate() não roda depois que o componente sai da tela: o resultado tem de ser guardado no onSuccess do próprio hook. O resultado sai da guarda ao fechar o diálogo e ao começar outra exportação do mesmo pack e formato. O comportamento do pacote para servidor não pode mudar: os testes dele continuam passando com a mesma exigência. Nenhum desenho novo: o mesmo diálogo de resultado, que abre ao voltar. NÃO crie aviso rápido: na exportação que deu certo, o aviso de conclusão que já existe (useOperations / OperationToast) basta, e o do servidor só aparece quando a verificação falha ou trava.

## Achados

### pa-39: Sair de Exportar durante a exportação faz a tela não mostrar onde o arquivo ficou

- **Gravidade:** média · **Esforço:** M · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/export/components/ExportAction.tsx:46`
- **Também em:** `apps/desktop/src/features/export/prism/PrismPanel.tsx:51`, `apps/desktop/src/features/export/server-pack/store.ts`, `apps/desktop/src/features/export/server-pack/ServerPackPanel.tsx`, `apps/desktop/src/features/export/formats/FormatAction.tsx`, `apps/desktop/src/features/export/ExportPage.test.tsx`

**Resumo.** Se a pessoa sai de Exportar enquanto a exportação roda, ao voltar a tela não diz onde o arquivo ficou. Passa a mostrar o resultado, como já faz o pacote para servidor.

**O defeito.** Sair de Exportar durante a exportação faz a tela não mostrar onde o arquivo ficou

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O resultado mora no useState do componente; ao desmontar, se perde. O pacote para servidor já guarda em store.ts (useServerPackResults).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: os três componentes guardam o resultado em useState. O aviso e a guarda do servidor moram em server-pack/api.ts (keep/visible) e store.ts, e ExportPage.tsx:39 escolhe a aba por eles: a generalização passa por esses arquivos também.

SEGUNDA PASSADA DO PLANEJADOR (depois da crítica; por leitura, no tronco aa6cc159):

"O mesmo aviso com ação que o servidor já dá" não existe: keepResult (server-pack/api.ts) só avisa quando a verificação falha ou trava, sem ação; no sucesso, só guarda o resultado.

**Quando acontece.** Exportar para o Modrinth, ir a Mods, voltar: aparece só o toast de concluído; o caminho não está em lugar nenhum.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Generalizar features/export/server-pack/store.ts num store de resultados por pack e formato e usá-lo nos três componentes: ao terminar, o resultado fica guardado e o diálogo aparece ao voltar para Exportar. Nenhum aviso novo: o de conclusão, que a gaveta de Tarefas já mostra, continua sozinho. O aviso do pacote para servidor (só quando a verificação falha ou trava, fixo e sem botão) fica exatamente como está. Só interface.

**Teste que deve falhar antes do conserto.** ExportPage.test.tsx: iniciar, desmontar, resolver o comando, montar de novo: o diálogo de resultado mostra o caminho. Hoje não aparece.

**Risco do conserto.** Um resultado velho reaparecendo: limpar ao fechar o diálogo e ao começar outra exportação, como o do servidor.

**De onde veio.** docs/versoes/1.1.3.md:240 (item notas-67 de pendentes/a/levantamento)
