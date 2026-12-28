/**
 * O histórico de desempenho (`perf_history`): só números agregados, sem a impressão do
 * computador nem as árvores. A chave fica **sob** as sessões gravadas do pack
 * (`testKeys.sessions`): o fim de um teste atualiza a página, o bloco e o aviso sem clique.
 */
import { useQuery } from '@tanstack/react-query';

import { commands, type PackId } from '../../../lib/ipc/bindings';
import { commandQuery } from '../../../lib/ipc/query';
import { testKeys } from '../../test/api';

export const perfHistoryKeys = {
  /** Todas as visões do pack: os perfis do teste mudam o que elas mostram. */
  all: (packId: PackId) => [...testKeys.sessions(packId), 'perf-history'] as const,
  view: (packId: PackId, profile: string | null, session: string | null) =>
    [...perfHistoryKeys.all(packId), profile, session] as const,
};

/**
 * `profile`: o perfil escolhido (`null` = o ativo). `session`: o teste na tela (o resultado),
 * que dá a referência de ajustes.
 */
export function usePerfHistory(
  packId: PackId,
  {
    profile = null,
    session = null,
    enabled = true,
  }: { profile?: string | null; session?: string | null; enabled?: boolean } = {},
) {
  return useQuery({
    ...commandQuery(perfHistoryKeys.view(packId, profile, session), () =>
      commands.perfHistory(packId, profile, session),
    ),
    // Sempre relido: uma versão salva ou um arquivo mudado por fora mudam a atribuição.
    staleTime: 0,
    enabled,
  });
}
