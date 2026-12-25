/**
 * O Java e os opcionais do perfil ativo mudam o que a verificação do pack confere: trocar, editar
 * ou apagar um perfil relê o relatório de Problemas e a nota de saúde.
 */
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { describe, expect, it } from 'vitest';

import type { PackId } from '../../../lib/ipc/bindings';
import { mockBackend } from '../../../test/backend';
import { diagnosticsKeys } from '../../diagnostics/api';
import { healthKeys } from '../../diagnostics/health/api';
import { useDeleteProfile, useSaveProfiles, useSelectProfile } from './api';
import { makeProfile, profilesHandlers } from './profiles.fixtures';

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

describe('mudanças nos perfis do teste', () => {
  it.each([
    ['trocar o ativo', () => useSelectProfile(PACK), 'perfil-1'],
    ['apagar', () => useDeleteProfile(PACK), 'perfil-1'],
    ['salvar os ajustes', () => useSaveProfiles(PACK), [makeProfile('default', '')]],
  ] as const)('%s invalida o relatório de Problemas e a saúde do pack', async (_, hook, args) => {
    mockBackend(profilesHandlers().handlers);
    const { wrapper, invalidated } = clientWithReport();
    const { result } = renderHook(hook as () => { mutateAsync: (args: unknown) => unknown }, {
      wrapper,
    });
    await act(async () => {
      await result.current.mutateAsync(args);
    });
    expect(invalidated()).toEqual([true, true]);
  });
});
