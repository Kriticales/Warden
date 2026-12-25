/**
 * O resultado da geração do pacote para servidor que a pessoa ainda não viu, um por pack. O
 * teste leva minutos e a tela pode ser trocada no meio: guardado aqui, e não no painel, o
 * resultado continua valendo até o diálogo dele ser fechado.
 */
import { create } from 'zustand';

import { dismissToast } from '../../../components/ui/toast';
import type { PackId, ServerPackRun } from '../../../lib/ipc/bindings';

interface UnseenResult {
  run: ServerPackRun;
  /** O aviso mostrado porque o painel não estava na tela; sai junto com o resultado. */
  toastId: number | null;
}

interface ServerPackResults {
  results: Partial<Record<PackId, UnseenResult>>;
  /** O pack cujo painel está na tela. */
  visible: PackId | null;
  keep: (packId: PackId, run: ServerPackRun, toastId?: number | null) => void;
  /** Resultado visto, ou outra geração do mesmo pack começando. */
  clear: (packId: PackId) => void;
  setVisible: (packId: PackId | null) => void;
}

export const useServerPackResults = create<ServerPackResults>()((set, get) => ({
  results: {},
  visible: null,
  keep: (packId, run, toastId = null) => {
    set((state) => ({ results: { ...state.results, [packId]: { run, toastId } } }));
  },
  clear: (packId) => {
    const current = get().results[packId];
    if (!current) return;
    if (current.toastId !== null) dismissToast(current.toastId);
    set((state) => ({ results: { ...state.results, [packId]: undefined } }));
  },
  setVisible: (visible) => {
    set({ visible });
  },
}));
