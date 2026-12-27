/**
 * Ponto de entrada de "Procurar substituto" (SPEC T29). A busca de substitutos é da W-05: quando
 * ela criar `replacements/entry.tsx`, exportando `ReplacementAction`, o botão aparece em cada
 * mod com problema, sem editar nada aqui. Sem ela, não há botão (nenhum botão que não faz nada).
 */
import type { ComponentType } from 'react';

import type { PackId } from '../../lib/ipc/bindings';

export interface ReplacementActionProps {
  packId: PackId;
  /** Caminho do metafile do mod a substituir. */
  path: string;
  name: string;
}

interface Entry {
  ReplacementAction: ComponentType<ReplacementActionProps>;
}

const modules = import.meta.glob<Entry>('./replacements/entry.tsx', { eager: true });

export const ReplacementAction = Object.values(modules)[0]?.ReplacementAction ?? null;
