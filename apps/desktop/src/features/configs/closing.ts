/**
 * Fechar a janela com alterações não salvas em Configs (SPEC T12, "Regras").
 *
 * O `beforeunload` do navegador não basta: no Windows, o Tauri fecha o WebView2 sem dispará-lo. O
 * que segura a janela é um ouvinte de `tauri://close-requested`, e o Tauri a segura **sempre** que
 * existe um. Por isso ele só existe enquanto há algo a perder.
 *
 * Para fechar de verdade, o ouvinte sai primeiro e o pedido de fechar é repetido com `close`, nunca
 * com `destroy`: assim ele passa de novo pelo Rust, que com o jogo aberto pergunta antes de parar o
 * jogo (`game-quit-requested`; CA-T13-07). Usar `listen` e não `onCloseRequested` também é de
 * propósito: o segundo destrói a janela sozinho quando ninguém o impede.
 */
import { TauriEvent } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useRef } from 'react';

import { log } from '../../lib/log';

/** Os ouvintes que estão segurando a janela agora. */
const holds = new Set<symbol>();

/**
 * Se a pergunta das alterações não salvas vem antes. A pergunta do jogo aberto, que responde ao
 * mesmo pedido de fechar, espera a sua vez: o pedido é repetido depois que esta for resolvida.
 */
export function isCloseHeld(): boolean {
  return holds.size > 0;
}

/** Segura a janela. A função devolvida solta e termina quando o Rust já tirou o ouvinte. */
function holdWindow(onRequest: () => void): () => Promise<void> {
  const hold = Symbol('janela segura');
  let released: Promise<void> | null = null;

  const listen = async () => {
    try {
      const unlisten = await getCurrentWindow().listen(TauriEvent.WINDOW_CLOSE_REQUESTED, () => {
        if (released === null) onRequest();
      });
      if (released === null) holds.add(hold);
      return unlisten;
    } catch (error) {
      log.error('falha ao segurar a janela com alterações não salvas', error);
      return null;
    }
  };
  const listening = listen();

  const release = async () => {
    holds.delete(hold);
    // O tipo diz `void`, mas o Tauri devolve a promessa do Rust, e é preciso esperar por ela.
    const unlisten: (() => unknown) | null = await listening;
    try {
      await unlisten?.();
    } catch (error) {
      log.error('falha ao soltar a janela', error);
    }
  };
  return () => (released ??= release());
}

/**
 * Enquanto `active`, fechar a janela chama `onRequest` em vez de fechar. Devolve a função que
 * fecha a janela de verdade, depois de a pessoa decidir.
 */
export function useCloseGuard(active: boolean, onRequest: () => void): () => Promise<void> {
  const latest = useRef(onRequest);
  useEffect(() => {
    latest.current = onRequest;
  });
  const release = useRef<(() => Promise<void>) | null>(null);
  useEffect(() => {
    if (!active) return undefined;
    const current = holdWindow(() => {
      latest.current();
    });
    release.current = current;
    return () => {
      void current();
    };
  }, [active]);
  return useCallback(async () => {
    await release.current?.();
    try {
      await getCurrentWindow().close();
    } catch (error) {
      log.error('falha ao fechar a janela', error);
    }
  }, []);
}
