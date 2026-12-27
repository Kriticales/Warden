/**
 * Gravação de notas e grupos (`annotation_set_note`, `groups_create`, `items_set_groups`). A
 * leitura vem junto do inventário (`inventory_list`), que as telas já fazem.
 */
import { commands, type PackId } from '../../../lib/ipc/bindings';
import { queryKeys } from '../../../lib/ipc/keys';
import { useCommandMutation } from '../../../lib/ipc/query';
import { packsKeys } from '../../packs/api';
import { editorKeys } from '../api';

/** Uma nota ou um grupo novo muda a lista e as alterações não salvas. */
function annotationsChanged(packId: PackId) {
  return {
    announcedKeys: [queryKeys.packArea(packId, 'inventory'), queryKeys.packArea(packId, 'history')],
    invalidates: [packsKeys.row(packId), packsKeys.list],
    waitForInvalidation: [editorKeys.inventory(packId)],
  } as const;
}

export function useSetNote(packId: PackId) {
  return useCommandMutation(
    ({ path, note }: { path: string; note: string }) =>
      commands.annotationSetNote(packId, path, note),
    // Uma gravação de cada vez, na ordem em que saíram do campo: vale o último texto.
    { ...annotationsChanged(packId), scope: { id: `nota:${packId}` } },
  );
}

export function useCreateGroup(packId: PackId) {
  return useCommandMutation(
    (name: string) => commands.groupsCreate(packId, name),
    annotationsChanged(packId),
  );
}

/** Põe ou tira os itens de um grupo, numa gravação só. */
export function useSetGroups(packId: PackId) {
  return useCommandMutation(
    ({ paths, id, checked }: { paths: string[]; id: string; checked: boolean }) =>
      commands.itemsSetGroups(packId, paths, id, checked),
    annotationsChanged(packId),
  );
}
