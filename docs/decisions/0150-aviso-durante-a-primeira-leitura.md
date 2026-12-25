# ADR-0150: aviso de mudança durante a primeira leitura não se perde

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado acab-48)

## Contexto

As telas se mantêm atuais assim: o backend grava, avisa, e a interface invalida as consultas do TanStack Query, que leem de novo (ARCHITECTURE §18).

No `query-core` 5.104.1, invalidar uma consulta que está sendo lida só começa outra leitura se ela já tem dado. Na primeira leitura não há dado: a biblioteca devolve a leitura em andamento e, quando ela termina, apaga a marca de inválida. Se essa leitura saiu do disco antes da mudança, a tela fica com o dado velho até a invalidação seguinte.

O caso visto foi o teste E2E da conversa sem pack: a lista dizia "Respondida" e a conversa aberta continuava em "Sculk lendo…". A regra é da biblioteca, então vale para qualquer consulta do app.

## Decisão

`createQueryClient` devolve um `WardenQueryClient` (`apps/desktop/src/lib/ipc/query-client.ts`), que estende o `QueryClient` e muda só `invalidateQueries`:

- **A invalidação é repetida quando a primeira leitura termina,** com dado ou com erro, na mesma consulta e com o mesmo `refetchType`.
- **Vários avisos durante a mesma leitura dão uma releitura só.** Se outra leitura já começou quando a primeira termina, ela é posterior à mudança e basta.
- **Consulta sem tela não é relida.** Ela fica marcada como inválida e é relida quando a tela abrir, mesmo com `staleTime` infinito.
- **A promessa inclui a releitura** das consultas que estão na tela, para a mutation que espera a invalidação terminar com o dado novo.

Só a API pública da biblioteca é usada (`Query.promise`, `Query.state`, `isActive`).

## Alternativas consideradas

- **Cancelar a primeira leitura e começar outra:** uma rajada de avisos adiaria a tela sem limite, e quem espera a leitura receberia um erro de cancelamento.
- **Ouvir a ação `invalidate` do cache:** depois de um erro a consulta já está marcada como inválida, a ação não é disparada, e o aviso se perderia em "Tentar de novo".
- **Releitura periódica na conversa do Sculk:** esconderia o defeito numa tela e o deixaria nas outras.

## Consequências

- Uma leitura a mais, só quando algo é invalidado durante a primeira leitura. Consultas de rede podem repetir um pedido nesse caso.
- O dado velho pode aparecer por um instante antes do novo.
- A garantia é do cliente criado por `createQueryClient`. Teste que cria `new QueryClient()` direto não a tem.
- Ao atualizar o TanStack Query, os testes de `lib/ipc/query.test.tsx` conferem se a regra continua valendo.
