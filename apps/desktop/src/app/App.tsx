import { QueryClientProvider, type QueryClient } from '@tanstack/react-query';
import { RouterProvider, type RouterHistory } from '@tanstack/react-router';
import { useEffect, useState } from 'react';

import { TooltipProvider } from '../components/ui/tooltip';
import { WardenQueryClient } from '../lib/ipc/query-client';
import { createAppRouter } from './router';
import { installWindowFocus } from './window-focus';

interface AppProps {
  /** Histórico do roteador; os testes usam um em memória. */
  history?: RouterHistory;
  /** Cliente do TanStack Query; os testes passam um novo a cada caso. */
  queryClient?: QueryClient;
}

/**
 * Cliente do TanStack Query do app: erro aparece na hora (sem novas tentativas automáticas).
 *
 * Consultas e mutations são comandos locais do Rust, não chamadas de rede: rodam mesmo sem
 * internet (SPEC §7), e quem precisa dela devolve o próprio erro. No modo padrão (`online`), a
 * biblioteca as deixaria em pausa, sem erro, até a conexão voltar. Com `always`, ela deixa de
 * reler as consultas velhas quando a conexão volta; por isso o `refetchOnReconnect` explícito.
 *
 * É um `WardenQueryClient`: aviso de mudança que chega durante a primeira leitura não se perde.
 */
export function createQueryClient(): QueryClient {
  return new WardenQueryClient({
    defaultOptions: {
      queries: { retry: false, networkMode: 'always', refetchOnReconnect: true },
      mutations: { networkMode: 'always' },
    },
  });
}

/** Raiz da interface: cliente do TanStack Query, tooltips e roteador. */
export function App({ history, queryClient: givenClient }: AppProps) {
  const [queryClient] = useState(() => givenClient ?? createQueryClient());
  const [router] = useState(() => createAppRouter(queryClient, history));
  useEffect(() => installWindowFocus(queryClient), [queryClient]);
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
