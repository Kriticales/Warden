import { onlineManager, QueryClientProvider, useQuery } from '@tanstack/react-query';
import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { createQueryClient } from '../../app/App';
import { deferred } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { commandError, commandQuery, useCommandMutation } from './query';
import { CommandError, type CommandResult } from './result';

function wrapperWith(client = createQueryClient()) {
  return {
    client,
    wrapper: ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  };
}

const ok = <T,>(data: T): Promise<CommandResult<T>> => Promise.resolve({ status: 'ok', data });

describe('commandQuery', () => {
  it('entrega o dado do comando', async () => {
    const { wrapper } = wrapperWith();
    const { result } = renderHook(() => useQuery(commandQuery(['x'], () => ok(7))), { wrapper });
    await waitFor(() => {
      expect(result.current.data).toBe(7);
    });
  });

  it('erro do comando vira CommandError com o AppError', async () => {
    const appError = makeAppError({ domain: 'core', code: 'TIMEOUT' });
    const { wrapper } = wrapperWith();
    const { result } = renderHook(
      () =>
        useQuery(
          commandQuery(['y'], () =>
            Promise.resolve<CommandResult<number>>({ status: 'error', error: appError }),
          ),
        ),
      { wrapper },
    );
    await waitFor(() => {
      expect(result.current.isError).toBe(true);
    });
    expect(result.current.error).toBeInstanceOf(CommandError);
    expect(commandError(result.current.error)).toBe(appError);
    expect(commandError(new Error('outro'))).toBeNull();
  });
});

describe('useCommandMutation', () => {
  it('invalida as chaves ao terminar e chama o onSettled de quem usa', async () => {
    const { client, wrapper } = wrapperWith();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const onSettled = vi.fn();
    const command = vi.fn((value: number) => ok(value * 2));
    const { result } = renderHook(
      () => useCommandMutation(command, { invalidates: [['pack', 'p1', 'inventory']], onSettled }),
      { wrapper },
    );
    let data: number | undefined;
    await act(async () => {
      data = await result.current.mutateAsync(21);
    });
    expect(data).toBe(42);
    expect(command).toHaveBeenCalledWith(21);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['pack', 'p1', 'inventory'] });
    expect(onSettled).toHaveBeenCalledTimes(1);
  });

  it('também invalida quando falha (a escrita pode ter mudado parte do pack)', async () => {
    const { client, wrapper } = wrapperWith();
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const appError = makeAppError({ domain: 'core', code: 'IO' });
    const { result } = renderHook(
      () =>
        useCommandMutation(
          () => Promise.resolve<CommandResult<null>>({ status: 'error', error: appError }),
          { invalidates: [['app', 'operations']] },
        ),
      { wrapper },
    );
    await act(async () => {
      await result.current.mutateAsync(undefined).catch(() => undefined);
    });
    await waitFor(() => {
      expect(result.current.error?.appError).toBe(appError);
    });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['app', 'operations'] });
  });

  /** Uma consulta na tela, já lida, cuja releitura só termina quando o teste manda. */
  function slowReread(waitForInvalidation = true) {
    const { wrapper } = wrapperWith();
    const reread = deferred<CommandResult<number>>();
    const read = vi
      .fn<() => Promise<CommandResult<number>>>()
      .mockImplementationOnce(() => ok(1))
      .mockImplementation(() => reread.promise);
    const { result } = renderHook(
      () => ({
        query: useQuery(commandQuery(['pack', 'p1', 'inventory'], read)),
        mutation: useCommandMutation(() => ok('gravado'), {
          invalidates: [['pack', 'p1', 'inventory']],
          waitForInvalidation,
        }),
      }),
      { wrapper },
    );
    return { result, read, reread };
  }

  it('por padrão só termina depois da releitura', async () => {
    const { result, read, reread } = slowReread();
    await waitFor(() => {
      expect(result.current.query.data).toBe(1);
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(read).toHaveBeenCalledTimes(2);
    });
    expect(result.current.mutation.isPending).toBe(true);
    reread.resolve({ status: 'ok', data: 2 });
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(result.current.query.data).toBe(2);
  });

  it('com waitForInvalidation falso termina com a releitura ainda em andamento', async () => {
    const { result, read, reread } = slowReread(false);
    await waitFor(() => {
      expect(result.current.query.data).toBe(1);
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(read).toHaveBeenCalledTimes(2);
    expect(result.current.query.data).toBe(1);
    reread.resolve({ status: 'ok', data: 2 });
    await waitFor(() => {
      expect(result.current.query.data).toBe(2);
    });
  });
});

describe('mutation que espera só algumas das consultas invalidadas', () => {
  const AREA = ['pack', 'p1', 'inventory'] as const;
  const LIST = [...AREA, 'list'] as const;
  const DETAILS = [...AREA, 'details', 'mod'] as const;

  /** A lista e os detalhes na tela; `first`: a primeira leitura da lista também fica presa. */
  function listAndDetails(first?: Promise<CommandResult<string>>) {
    const { wrapper } = wrapperWith();
    const list = deferred<CommandResult<string>>();
    const readList = vi
      .fn<() => Promise<CommandResult<string>>>()
      .mockImplementationOnce(() => first ?? ok('velha'))
      .mockImplementation(() => list.promise);
    // Os detalhes vão à internet: a releitura nunca volta.
    const readDetails = vi
      .fn<() => Promise<CommandResult<string>>>()
      .mockImplementationOnce(() => ok('detalhes'))
      .mockImplementation(() => new Promise(() => undefined));
    const { result } = renderHook(
      () => ({
        list: useQuery(commandQuery(LIST, readList)),
        details: useQuery(commandQuery(DETAILS, readDetails)),
        mutation: useCommandMutation(() => ok('gravado'), {
          invalidates: [AREA],
          waitForInvalidation: [LIST],
        }),
      }),
      { wrapper },
    );
    return { result, list, readList, readDetails };
  }

  it('termina com a lista já nova, sem esperar os detalhes', async () => {
    const { result, list, readList, readDetails } = listAndDetails();
    await waitFor(() => {
      expect(result.current.list.data).toBe('velha');
      expect(result.current.details.data).toBe('detalhes');
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(readList).toHaveBeenCalledTimes(2);
    });
    expect(readDetails).toHaveBeenCalledTimes(2);
    expect(result.current.mutation.isPending).toBe(true);
    list.resolve({ status: 'ok', data: 'nova' });
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(result.current.list.data).toBe('nova');
    expect(result.current.details.isFetching).toBe(true);
    // A espera se junta à releitura que a invalidação começou.
    expect(readList).toHaveBeenCalledTimes(2);
  });

  it('gravação durante a primeira leitura da lista: espera a repetição, não o dado velho', async () => {
    const first = deferred<CommandResult<string>>();
    const { result, list, readList } = listAndDetails(first.promise);
    await waitFor(() => {
      expect(result.current.details.data).toBe('detalhes');
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(result.current.mutation.isPending).toBe(true);
    });
    first.resolve({ status: 'ok', data: 'velha' });
    await waitFor(() => {
      expect(readList).toHaveBeenCalledTimes(2);
    });
    expect(result.current.mutation.isPending).toBe(true);
    list.resolve({ status: 'ok', data: 'nova' });
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(result.current.list.data).toBe('nova');
  });
});

describe('chaves que o comando avisa por `pack-changed` (`announcedKeys`)', () => {
  const AREA = ['pack', 'p1', 'inventory'] as const;

  /** Uma consulta já lida, cada releitura presa até o teste liberar, e a mutation que avisa. */
  function announcedWrite(command: () => Promise<CommandResult<string>>) {
    const { client, wrapper } = wrapperWith();
    const rereads = [deferred<CommandResult<string>>(), deferred<CommandResult<string>>()] as const;
    const read = vi
      .fn<() => Promise<CommandResult<string>>>()
      .mockImplementationOnce(() => ok('velho'))
      .mockImplementationOnce(() => rereads[0].promise)
      .mockImplementationOnce(() => rereads[1].promise);
    const { result } = renderHook(
      () => ({
        query: useQuery(commandQuery(AREA, read)),
        mutation: useCommandMutation(command, { announcedKeys: [AREA] }),
      }),
      { wrapper },
    );
    /** O que a raiz do app faz ao ouvir o evento. */
    const event = () => client.invalidateQueries({ queryKey: AREA });
    return { client, result, read, rereads, event };
  }

  it('evento antes da resposta: uma releitura só, e a mutation termina com o dado novo', async () => {
    const answer = deferred<CommandResult<string>>();
    const { result, read, rereads, event } = announcedWrite(() => answer.promise);
    await waitFor(() => {
      expect(result.current.query.data).toBe('velho');
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(result.current.mutation.isPending).toBe(true);
    });
    act(() => {
      void event();
    });
    expect(read).toHaveBeenCalledTimes(2);
    await act(async () => {
      answer.resolve({ status: 'ok', data: 'gravado' });
      await answer.promise;
    });
    expect(result.current.mutation.isPending).toBe(true);
    rereads[0].resolve({ status: 'ok', data: 'novo' });
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(result.current.query.data).toBe('novo');
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('evento depois da resposta: a leitura de antes da gravação é descartada e fica o dado novo', async () => {
    const { result, read, rereads, event } = announcedWrite(() => ok('gravado'));
    await waitFor(() => {
      expect(result.current.query.data).toBe('velho');
    });
    // Leitura começada antes da gravação (a janela voltou ao foco, por exemplo).
    act(() => {
      void result.current.query.refetch();
    });
    await act(async () => {
      result.current.mutation.mutate(undefined);
      await Promise.resolve();
    });
    await act(async () => {
      void event();
      rereads[0].resolve({ status: 'ok', data: 'de antes da gravação' });
      await rereads[0].promise;
    });
    rereads[1].resolve({ status: 'ok', data: 'novo' });
    await waitFor(() => {
      expect(result.current.query.data).toBe('novo');
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(read).toHaveBeenCalledTimes(3);
    expect(result.current.query.isFetching).toBe(false);
  });

  it('em erro o comando não avisa: a leitura em andamento é descartada e refeita', async () => {
    const appError = makeAppError({ domain: 'core', code: 'IO' });
    const { result, read, rereads } = announcedWrite(() =>
      Promise.resolve({ status: 'error', error: appError }),
    );
    await waitFor(() => {
      expect(result.current.query.data).toBe('velho');
    });
    act(() => {
      void result.current.query.refetch();
    });
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(read).toHaveBeenCalledTimes(3);
    });
    rereads[1].resolve({ status: 'ok', data: 'novo' });
    await waitFor(() => {
      expect(result.current.mutation.isError).toBe(true);
    });
    expect(result.current.query.data).toBe('novo');
  });
});

describe('invalidação durante a primeira leitura (ADR-0150)', () => {
  const KEY = ['app', 'conversa'] as const;

  /** Leituras que só terminam quando o teste manda, uma por chamada. */
  function heldReads(count: number) {
    const reads = Array.from({ length: count }, () => deferred<CommandResult<string>>());
    const read = vi.fn<() => Promise<CommandResult<string>>>();
    for (const held of reads) read.mockImplementationOnce(() => held.promise);
    return {
      read,
      finish: (index: number, data: string) => {
        reads[index]?.resolve({ status: 'ok', data });
      },
      fail: (index: number) => {
        reads[index]?.resolve({ status: 'error', error: makeAppError() });
      },
    };
  }

  it('o dado velho que chega depois do aviso é relido, uma vez só para vários avisos', async () => {
    const { client, wrapper } = wrapperWith();
    const { read, finish } = heldReads(3);
    const { result } = renderHook(() => useQuery(commandQuery(KEY, read)), { wrapper });
    await waitFor(() => {
      expect(read).toHaveBeenCalledTimes(1);
    });
    const reread = Promise.all([
      client.invalidateQueries({ queryKey: ['app'] }),
      client.invalidateQueries({ queryKey: KEY }),
    ]);
    expect(read).toHaveBeenCalledTimes(1);
    finish(0, 'velho');
    await waitFor(() => {
      expect(result.current.data).toBe('velho');
    });
    finish(1, 'novo');
    await waitFor(() => {
      expect(result.current.data).toBe('novo');
    });
    await act(() => reread);
    expect(read).toHaveBeenCalledTimes(2);
    expect(client.getQueryState(KEY)).toMatchObject({ fetchStatus: 'idle', isInvalidated: false });
  });

  it('vale também na nova tentativa depois de um erro, ainda sem dado', async () => {
    const { client, wrapper } = wrapperWith();
    const { read, finish, fail } = heldReads(3);
    const { result } = renderHook(() => useQuery(commandQuery(KEY, read)), { wrapper });
    fail(0);
    await waitFor(() => {
      expect(result.current.isError).toBe(true);
    });
    act(() => {
      void result.current.refetch();
    });
    expect(read).toHaveBeenCalledTimes(2);
    void client.invalidateQueries({ queryKey: KEY });
    finish(1, 'velho');
    finish(2, 'novo');
    await waitFor(() => {
      expect(result.current.data).toBe('novo');
    });
    expect(read).toHaveBeenCalledTimes(3);
  });

  it('a primeira leitura que falha depois do aviso também é refeita', async () => {
    const { client, wrapper } = wrapperWith();
    const { read, finish, fail } = heldReads(2);
    const { result } = renderHook(() => useQuery(commandQuery(KEY, read)), { wrapper });
    void client.invalidateQueries({ queryKey: KEY });
    fail(0);
    finish(1, 'novo');
    await waitFor(() => {
      expect(result.current.data).toBe('novo');
    });
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('tela fechada no meio da primeira leitura: o dado fica vencido e é relido ao reabrir', async () => {
    const { client, wrapper } = wrapperWith();
    const { read, finish } = heldReads(2);
    const options = { ...commandQuery(KEY, read), staleTime: Infinity };
    const first = renderHook(() => useQuery(options), { wrapper });
    first.unmount();
    await client.invalidateQueries({ queryKey: KEY });
    finish(0, 'velho');
    await waitFor(() => {
      expect(client.getQueryState(KEY)).toMatchObject({ data: 'velho', isInvalidated: true });
    });
    // Sem tela, ninguém relê; só a marca fica.
    expect(read).toHaveBeenCalledTimes(1);
    finish(1, 'novo');
    const second = renderHook(() => useQuery(options), { wrapper });
    await waitFor(() => {
      expect(second.result.current.data).toBe('novo');
    });
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('a mutation que espera a releitura só termina com o dado novo', async () => {
    const { wrapper } = wrapperWith();
    const { read, finish } = heldReads(2);
    const { result } = renderHook(
      () => ({
        query: useQuery(commandQuery(KEY, read)),
        mutation: useCommandMutation(() => ok('gravado'), { invalidates: [KEY] }),
      }),
      { wrapper },
    );
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(result.current.mutation.isPending).toBe(true);
    });
    finish(0, 'velho');
    await waitFor(() => {
      expect(read).toHaveBeenCalledTimes(2);
    });
    expect(result.current.query.data).toBe('velho');
    expect(result.current.mutation.isPending).toBe(true);
    finish(1, 'novo');
    await waitFor(() => {
      expect(result.current.mutation.isSuccess).toBe(true);
    });
    expect(result.current.query.data).toBe('novo');
  });
});

describe('sem internet (evento `offline` da janela)', () => {
  afterEach(() => {
    onlineManager.setOnline(true);
  });

  it('consultas e mutations rodam na hora: os comandos são locais', async () => {
    onlineManager.setOnline(false);
    const { wrapper } = wrapperWith();
    const read = vi.fn(() => ok(7));
    const write = vi.fn(() => ok('gravado'));
    const { result } = renderHook(
      () => ({
        query: useQuery(commandQuery(['x'], read)),
        mutation: useCommandMutation(write),
      }),
      { wrapper },
    );
    act(() => {
      result.current.mutation.mutate(undefined);
    });
    await waitFor(() => {
      expect(result.current.query.data).toBe(7);
      expect(result.current.mutation.data).toBe('gravado');
    });
    expect(read).toHaveBeenCalledTimes(1);
    expect(write).toHaveBeenCalledTimes(1);
  });

  it('quando a conexão volta, a consulta que falhou é refeita sozinha', async () => {
    onlineManager.setOnline(false);
    const appError = makeAppError({ domain: 'core', code: 'TIMEOUT' });
    const { wrapper } = wrapperWith();
    const read = vi
      .fn<() => Promise<CommandResult<number>>>()
      .mockImplementationOnce(() => Promise.resolve({ status: 'error', error: appError }))
      .mockImplementation(() => ok(7));
    const { result } = renderHook(() => useQuery(commandQuery(['y'], read)), { wrapper });
    await waitFor(() => {
      expect(result.current.isError).toBe(true);
    });
    act(() => {
      onlineManager.setOnline(true);
    });
    await waitFor(() => {
      expect(result.current.data).toBe(7);
    });
    expect(read).toHaveBeenCalledTimes(2);
  });
});
