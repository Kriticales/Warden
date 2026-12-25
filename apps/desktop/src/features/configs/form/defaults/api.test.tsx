/**
 * "Restaurar padrão" em Problemas (C-06) invalida **todas** as consultas que mostram o arquivo
 * ou o pack: a seção Configs (árvore, arquivo aberto, busca e formulário), a linha do pack, a
 * lista de Meus packs e o relatório de Problemas, mesmo as que não estão na tela agora.
 *
 * A prévia no editor só entra no cache com o diálogo aberto, e continua na tela enquanto ele fecha.
 */
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { describe, expect, it } from 'vitest';

import type { PackId } from '../../../../lib/ipc/bindings';
import { mockBackend } from '../../../../test/backend';
import { diagnosticsKeys } from '../../../diagnostics/api';
import { packsKeys } from '../../../packs/api';
import { configsKeys } from '../../api';
import { searchKeys } from '../../search/api';
import { usePackRestoreWrite, useRestorePreview } from './api';

const PACK = 'pack-1' as PackId;
const FILE = 'config/chunks-server.toml';

describe('usePackRestoreWrite', () => {
  it('grava com o hash da leitura e invalida tudo o que mostra o arquivo e o pack', async () => {
    const backend = mockBackend({
      config_write: () => ({ hash: 'h2', size: 1, changed: true }),
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const keys = [
      configsKeys.tree(PACK, 'pack'),
      configsKeys.file(PACK, 'pack', FILE),
      searchKeys.query(PACK, 'pack', '', null, true),
      packsKeys.row(PACK),
      packsKeys.list,
      diagnosticsKeys.report(PACK),
    ];
    for (const key of keys) client.setQueryData(key, { visto: true });
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => usePackRestoreWrite(PACK), { wrapper });

    await act(async () => {
      await result.current.restore(FILE, { before: 'a = 900\n', after: 'a = 64\n', hash: 'h1' });
    });

    expect(backend.callsOf('config_write')[0]?.args).toMatchObject({
      packId: PACK,
      origin: 'pack',
      path: FILE,
      text: 'a = 64\n',
      expectedHash: 'h1',
    });
    for (const key of keys) {
      expect(client.getQueryState(key)?.isInvalidated, JSON.stringify(key)).toBe(true);
    }
  });
});

describe('useRestorePreview', () => {
  it('desligada, não guarda o texto e mantém a última prévia; reaberta, calcula a nova', async () => {
    const backend = mockBackend({
      config_restore_default: (args) => ({ text: `${String(args.text)}!`, keys: ['a'] }),
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const cachedTexts = () =>
      client
        .getQueryCache()
        .getAll()
        .filter((query) => query.queryHash.includes('a = '));
    const { result, rerender } = renderHook(
      ({ text, open }: { text: string; open: boolean }) =>
        useRestorePreview(PACK, FILE, text, null, open),
      { wrapper, initialProps: { text: 'a = 1', open: false } },
    );
    rerender({ text: 'a = 2', open: false });
    expect(cachedTexts()).toHaveLength(0);
    expect(result.current.data).toBeUndefined();

    rerender({ text: 'a = 2', open: true });
    await waitFor(() => {
      expect(result.current.data?.text).toBe('a = 2!');
    });
    // O diálogo fecha com animação: a diferença não some antes dele.
    rerender({ text: 'a = 2', open: false });
    expect(result.current.data?.text).toBe('a = 2!');

    // Outro texto: nunca a prévia antiga enquanto a nova é calculada.
    rerender({ text: 'a = 3', open: true });
    expect(result.current.data).toBeUndefined();
    await waitFor(() => {
      expect(result.current.data?.text).toBe('a = 3!');
    });
    expect(backend.callsOf('config_restore_default')).toHaveLength(2);
  });
});
