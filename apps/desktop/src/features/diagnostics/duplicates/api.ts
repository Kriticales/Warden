/**
 * Chamadas dos itens repetidos entre mods (ARCHITECTURE §21.5, domínio `duplicates`).
 *
 * A página fica sob a área `inventory` do pack: quando o inventário muda (`pack-changed`), ela é
 * relida, e um unificador recém-adicionado aparece na hora.
 */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';

import { isFinished } from '../../../app/tasks/operations';
import { useOperations } from '../../../app/tasks/useOperations';
import {
  commands,
  type DuplicatesView,
  type OperationSnapshot,
  type PackId,
} from '../../../lib/ipc/bindings';
import { queryKeys } from '../../../lib/ipc/keys';
import { commandQuery, useCommandMutation } from '../../../lib/ipc/query';

/** O tipo da tarefa de `duplicates_run` (`READ` em `commands/duplicates.rs`). */
const READ = 'duplicates.read';

export const duplicatesKey = (packId: PackId) =>
  [...queryKeys.packArea(packId, 'inventory'), 'duplicates'] as const;

/** A última verificação (`null`: nunca verificado, ou sem nenhum jar no computador). */
export function useDuplicates(packId: PackId) {
  return useQuery({
    ...commandQuery(duplicatesKey(packId), () => commands.duplicatesGet(packId)),
    staleTime: 0,
  });
}

/** "Verificar agora": o resultado entra direto no cache. */
export function useRunDuplicates(packId: PackId) {
  const queryClient = useQueryClient();
  return useCommandMutation(() => commands.duplicatesRun(packId), {
    onSuccess: (view) => {
      queryClient.setQueryData<DuplicatesView | null>(duplicatesKey(packId), view);
    },
  });
}

/**
 * A verificação deste pack em andamento, também a começada antes de abrir a página. Quando ela
 * termina, a página é relida.
 */
export function useRunningRead(packId: PackId): OperationSnapshot | null {
  const queryClient = useQueryClient();
  const operations = useOperations();
  const running =
    operations.data?.find(
      (operation) =>
        operation.kind === READ && operation.packId === packId && !isFinished(operation),
    ) ?? null;
  const active = running !== null;
  const wasActive = useRef(false);
  useEffect(() => {
    if (wasActive.current && !active) {
      void queryClient.invalidateQueries({ queryKey: duplicatesKey(packId) });
    }
    wasActive.current = active;
  }, [active, packId, queryClient]);
  return running;
}
