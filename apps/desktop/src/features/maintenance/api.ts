/**
 * Dados da manutenção dos mods (SPEC T29). O Rust decide quando ir à rede (Modrinth: 24 h de
 * cache; CurseForge: uma vez por execução, só na memória), então ler de novo é barato. A consulta
 * fica sob a área `inventory` do pack: o que muda no pack a relê.
 */
import { useQuery, useQueryClient } from '@tanstack/react-query';

import { commands, type MaintenanceReport, type PackId } from '../../lib/ipc/bindings';
import { queryKeys } from '../../lib/ipc/keys';
import { commandQuery, useCommandMutation } from '../../lib/ipc/query';

export const maintenanceKeys = {
  report: (packId: PackId) => [...queryKeys.packArea(packId, 'inventory'), 'maintenance'] as const,
};

/** A manutenção dos mods do pack: a primeira leitura é a verificação ao abrir o pack. */
export function useMaintenance(packId: PackId) {
  return useQuery({
    ...commandQuery(maintenanceKeys.report(packId), () => commands.maintenanceCheck(packId, false)),
    staleTime: 0,
  });
}

/** "Verificar agora": consulta as duas plataformas de novo. */
export function useVerifyMaintenance(packId: PackId) {
  const queryClient = useQueryClient();
  return useCommandMutation(() => commands.maintenanceCheck(packId, true), {
    onSuccess: (report) => {
      queryClient.setQueryData<MaintenanceReport>(maintenanceKeys.report(packId), report);
    },
  });
}
