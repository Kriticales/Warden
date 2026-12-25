/**
 * Reler ao voltar para a janela com Alt+Tab.
 *
 * O TanStack Query (`refetchOnWindowFocus`) só ouve `visibilitychange`, que não acontece quando a
 * janela perde e ganha o foco sem ficar escondida (por exemplo, com o jogo ao lado). Aqui o evento
 * `focus` da janela relê as consultas com a marca `READ_ON_WINDOW_FOCUS`, e só elas: ligar o
 * `focus` para todas releria a cada volta também as leituras pesadas (a lista de configs inteira,
 * as análises de exportação), que o vigia do pack já mantém em dia.
 */
import type { QueryClient } from '@tanstack/react-query';

declare module '@tanstack/react-query' {
  interface Register {
    queryMeta: {
      /** Relida a cada volta para a janela, enquanto está na tela. */
      readOnWindowFocus?: boolean;
    };
  }
}

/** O `meta` de uma leitura leve de algo que pode mudar por fora sem aviso do vigia do pack. */
export const READ_ON_WINDOW_FOCUS = { readOnWindowFocus: true } as const;

/** Voltas mais próximas que isto dividem uma leitura, feita no fim do intervalo. */
export const FOCUS_READ_INTERVAL_MS = 2000;

/** Liga a releitura na janela; devolve a função que a desliga. */
export function installWindowFocus(client: QueryClient, view: Window = window): () => void {
  let interval: number | null = null;
  let cameBackAgain = false;

  const read = () => {
    cameBackAgain = false;
    interval = view.setTimeout(() => {
      interval = null;
      if (cameBackAgain) read();
    }, FOCUS_READ_INTERVAL_MS);
    // Os erros ficam no estado de cada consulta. `cancelRefetch: false`: numa janela restaurada, o
    // `visibilitychange` já pode ter começado a mesma leitura.
    void client.refetchQueries(
      { type: 'active', predicate: (query) => query.meta?.readOnWindowFocus === true },
      { cancelRefetch: false },
    );
  };
  const onFocus = () => {
    if (interval === null) read();
    else cameBackAgain = true;
  };

  view.addEventListener('focus', onFocus);
  return () => {
    view.removeEventListener('focus', onFocus);
    if (interval !== null) view.clearTimeout(interval);
  };
}
