/**
 * As imagens dos mods da CurseForge na lista de Mods (SPEC T06). A lista é lida do disco e não
 * espera por elas; a consulta leva só os IDs dos projetos (`curseforge_icons`) e não recebe o
 * pack. Sem chave ou sem resposta, a linha fica com o desenho gerado, sem aviso.
 */
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';

import { commands, type InventoryItem, type PackId } from '../../lib/ipc/bindings';
import { queryKeys } from '../../lib/ipc/keys';
import { commandQuery } from '../../lib/ipc/query';

/** O projeto de um item que ainda não tem imagem e pode recebê-la. */
function wantedProject(item: InventoryItem): string | null {
  const wants = item.source === 'curseforge' && item.state === 'ok' && item.iconUrl === null;
  return wants ? item.projectId : null;
}

/** Os mesmos itens, com a imagem preenchida nos da CurseForge que a têm. */
export function useItemsWithIcons(packId: PackId, items: InventoryItem[]): InventoryItem[] {
  const ids = useMemo(
    () => [...new Set(items.map(wantedProject).filter((id) => id !== null))].sort(),
    [items],
  );
  // Começa por `['pack', …]`, o que salvar ou remover a chave invalida, e fica fora das áreas do
  // pack, para uma mudança nos arquivos não pedir as imagens de novo.
  const { data } = useQuery({
    ...commandQuery([...queryKeys.pack(packId), 'curseforgeIcons', ...ids], () =>
      commands.curseforgeIcons(ids),
    ),
    enabled: ids.length > 0,
    staleTime: Infinity,
    refetchOnWindowFocus: false,
    // Adicionar um mod muda a consulta: as imagens que já estão à vista não podem piscar.
    placeholderData: keepPreviousData,
  });
  // A consulta seguinte pode falhar, e aí a `useQuery` não tem dados: ficam os que já chegaram.
  // Uma resposta vazia (chave removida) é resposta, e tira as imagens.
  const [arrived, setArrived] = useState(data);
  if (data !== undefined && data !== arrived) setArrived(data);
  const icons = data ?? arrived;
  return useMemo(() => {
    if (!icons?.length) return items;
    const urls = new Map(icons.map((icon) => [icon.projectId, icon.iconUrl]));
    // Quem não ganha imagem continua o mesmo objeto, e a linha dele não é redesenhada.
    return items.map((item) => {
      const project = wantedProject(item);
      const iconUrl = project === null ? undefined : urls.get(project);
      return iconUrl === undefined ? item : { ...item, iconUrl };
    });
  }, [items, icons]);
}
