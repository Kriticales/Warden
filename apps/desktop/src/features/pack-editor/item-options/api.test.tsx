/**
 * As escolhas dos opcionais do teste mudam o que a verificação do pack confere: gravá-las relê o
 * relatório de Problemas (que o backend passa a dar como velho) e a nota de saúde.
 */
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { describe, expect, it } from 'vitest';

import type { PackId } from '../../../lib/ipc/bindings';
import { mockBackend } from '../../../test/backend';
import { diagnosticsKeys } from '../../diagnostics/api';
import { healthKeys } from '../../diagnostics/health/api';
import { useSetOptionalChoices } from './api';

const PACK = 'pack-1' as PackId;

function clientWithReport() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const keys = [diagnosticsKeys.report(PACK), healthKeys.pack(PACK)];
  for (const key of keys) client.setQueryData(key, { visto: true });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return {
    wrapper,
    invalidated: () => keys.map((key) => client.getQueryState(key)?.isInvalidated),
  };
}

describe('useSetOptionalChoices', () => {
  it('invalida o relatório de Problemas e a saúde do pack', async () => {
    mockBackend({ instance_set_optional_choices: () => null });
    const { wrapper, invalidated } = clientWithReport();
    const { result } = renderHook(() => useSetOptionalChoices(PACK), { wrapper });
    await act(async () => {
      await result.current.mutateAsync({ 'mods/sodium.pw.toml': true });
    });
    expect(invalidated()).toEqual([true, true]);
  });
});
