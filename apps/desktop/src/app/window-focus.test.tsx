/**
 * Voltar para a janela com Alt+Tab (evento `focus`, sem `visibilitychange`) relê só as consultas
 * marcadas que estão na tela, uma vez por volta, e quais consultas de Configs têm a marca.
 */
import { QueryClientProvider, QueryObserver, type QueryKey } from '@tanstack/react-query';
import { renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { useConfigFile, useConfigTree } from '../features/configs/api';
import { usePreserve } from '../features/configs/form/api';
import { useConfigCompare, useConfigOverview } from '../features/configs/places/api';
import { useScriptProblems } from '../features/configs/scripts/api';
import type { PackId } from '../lib/ipc/bindings';
import { mockBackend } from '../test/backend';
import { createQueryClient } from './App';
import { FOCUS_READ_INTERVAL_MS, installWindowFocus, READ_ON_WINDOW_FOCUS } from './window-focus';

const PACK = 'pack-1' as PackId;

const focusWindow = () => window.dispatchEvent(new Event('focus'));

describe('installWindowFocus', () => {
  const client = createQueryClient();
  let uninstall: () => void;
  let cleanups: (() => void)[] = [];

  beforeEach(() => {
    vi.useFakeTimers();
    client.mount();
    uninstall = installWindowFocus(client);
    cleanups = [
      uninstall,
      () => {
        client.unmount();
      },
    ];
  });

  afterEach(() => {
    for (const cleanup of cleanups) cleanup();
    client.clear();
    vi.useRealTimers();
  });

  /** Uma consulta na tela, já lida uma vez. */
  async function onScreen(
    queryKey: QueryKey,
    options: { marked?: boolean; always?: boolean; enabled?: boolean } = {},
  ) {
    const read = vi.fn(() => Promise.resolve(read.mock.calls.length));
    const observer = new QueryObserver(client, {
      queryKey,
      queryFn: read,
      enabled: options.enabled ?? true,
      ...(options.marked === false ? {} : { meta: READ_ON_WINDOW_FOCUS }),
      ...(options.always ? { refetchOnWindowFocus: 'always' as const } : {}),
    });
    const leave = observer.subscribe(() => undefined);
    cleanups.push(leave);
    await vi.advanceTimersByTimeAsync(0);
    return { read, leave };
  }

  it('relê só as consultas marcadas que estão na tela', async () => {
    const marked = await onScreen(['marcada']);
    // Sem a marca, nem `refetchOnWindowFocus: 'always'` (que segue o `visibilitychange`) relê.
    const plain = await onScreen(['comum'], { marked: false, always: true });
    const off = await onScreen(['desligada'], { enabled: false });
    const left = await onScreen(['fora da tela']);
    left.leave();

    focusWindow();
    await vi.advanceTimersByTimeAsync(0);

    expect(marked.read).toHaveBeenCalledTimes(2);
    expect(plain.read).toHaveBeenCalledTimes(1);
    expect(off.read).not.toHaveBeenCalled();
    expect(left.read).toHaveBeenCalledTimes(1);
  });

  it('com focus e visibilitychange juntos (janela restaurada), lê uma vez só', async () => {
    const { read } = await onScreen(['marcada'], { always: true });

    document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
    focusWindow();
    await vi.advanceTimersByTimeAsync(0);

    expect(read).toHaveBeenCalledTimes(2);
  });

  it('voltas seguidas viram uma leitura agora e uma no fim do intervalo', async () => {
    const { read } = await onScreen(['marcada']);

    focusWindow();
    await vi.advanceTimersByTimeAsync(FOCUS_READ_INTERVAL_MS / 2);
    focusWindow();
    focusWindow();
    await vi.advanceTimersByTimeAsync(0);
    expect(read).toHaveBeenCalledTimes(2);

    // O que mudou entre a primeira volta e a última não fica de fora.
    await vi.advanceTimersByTimeAsync(FOCUS_READ_INTERVAL_MS / 2);
    expect(read).toHaveBeenCalledTimes(3);

    // Sem volta nova, nada mais é lido.
    await vi.advanceTimersByTimeAsync(FOCUS_READ_INTERVAL_MS * 3);
    expect(read).toHaveBeenCalledTimes(3);
  });

  it('desligado, não lê mais, nem a leitura que esperava o fim do intervalo', async () => {
    const { read } = await onScreen(['marcada']);
    focusWindow();
    focusWindow();
    await vi.advanceTimersByTimeAsync(0);
    expect(read).toHaveBeenCalledTimes(2);

    uninstall();
    focusWindow();
    await vi.advanceTimersByTimeAsync(FOCUS_READ_INTERVAL_MS * 2);
    expect(read).toHaveBeenCalledTimes(2);
  });
});

describe('consultas de Configs com a marca', () => {
  it('só as que leem poucos arquivos: a lista inteira fica de fora', () => {
    mockBackend({});
    const client = createQueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    renderHook(
      () => {
        useConfigFile(PACK, 'instance', 'config/a.toml');
        useConfigCompare(PACK, 'config/a.toml');
        useScriptProblems(PACK, true, false);
        usePreserve(PACK, 'config/a.toml', true);
        useConfigTree(PACK, 'pack');
        useConfigOverview(PACK);
      },
      { wrapper },
    );

    const queries = client.getQueryCache().getAll();
    const marked = queries.filter((query) => query.meta?.readOnWindowFocus === true);
    expect(queries).toHaveLength(6);
    expect(marked.map((query) => query.queryKey)).toEqual([
      ['pack', PACK, 'configs', 'instance', 'file', 'config/a.toml'],
      ['pack', PACK, 'configs', 'compare', 'config/a.toml'],
      ['pack', PACK, 'scripts-test', 'problems', 'none'],
      ['pack', PACK, 'configs', 'preserve', 'config/a.toml'],
    ]);
  });
});
