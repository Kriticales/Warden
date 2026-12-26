/**
 * O aviso das configs pessoais que ainda estão no pack (ADR-0067; a faixa é o
 * `PersonalMigration`): em quais packs a pessoa escolheu "Agora não" e se já se sabe se o aviso
 * entra. A seção Mods espera por isso para abrir: assim os dois surgem juntos, e o aviso não
 * empurra os botões da lista depois.
 */
import { create } from 'zustand';

import type { PackId } from '../../../lib/ipc/bindings';
import { usePersonalInPack } from './api';

/** Packs em que a pessoa escolheu "Agora não" nesta abertura do app. */
const usePostponed = create<{ packs: ReadonlySet<PackId> }>()(() => ({ packs: new Set() }));

/** "Agora não": pergunta de novo na próxima vez que o app abrir. */
export function postponePersonalNotice(packId: PackId): void {
  usePostponed.setState(({ packs }) => ({ packs: new Set(packs).add(packId) }));
}

/** A pessoa escolheu "Agora não" neste pack. */
export function usePersonalNoticePostponed(packId: PackId): boolean {
  return usePostponed(({ packs }) => packs.has(packId));
}

/**
 * Já se sabe se o aviso entra. É a mesma consulta da faixa, então as duas partes mudam no mesmo
 * desenho. Uma falha também é resposta (segue sem aviso), e vale daí em diante: `isPending` voltaria
 * a valer na releitura depois de uma falha, e a lista sumiria da tela.
 */
export function usePersonalNoticeReady(packId: PackId): boolean {
  const postponed = usePersonalNoticePostponed(packId);
  const { isFetched } = usePersonalInPack(packId, !postponed);
  // Adiado, a consulta fica desligada e nunca responderia.
  return postponed || isFetched;
}
