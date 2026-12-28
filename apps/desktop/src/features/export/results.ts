/**
 * O resultado de uma exportação que a pessoa ainda não viu, um por pack e formato. A exportação
 * leva de segundos a minutos e a tela pode ser trocada no meio: guardado aqui, e não no painel,
 * o resultado continua valendo até o diálogo dele ser fechado.
 */
import { create } from 'zustand';

import { dismissToast } from '../../components/ui/toast';
import type {
  ExportResult,
  FormatExportResult,
  PackId,
  PrismResult,
  ServerPackRun,
} from '../../lib/ipc/bindings';
import type { UiFormat } from './model';

interface ResultOf {
  folder: ExportResult;
  zip: ExportResult;
  mrpack: FormatExportResult;
  curseforge: FormatExportResult;
  prism: PrismResult;
  server: ServerPackRun;
}

interface Unseen<F extends UiFormat> {
  value: ResultOf[F];
  /** O aviso mostrado porque o painel não estava na tela; sai junto com o resultado. */
  toastId: number | null;
}

/** Os resultados de um pack. A ordem das chaves é a de chegada: a última é a mais nova. */
type PackResults = { [F in UiFormat]?: Unseen<F> };

interface ExportResults {
  results: Partial<Record<PackId, PackResults>>;
  /** O pack cujo painel do pacote para servidor está na tela. */
  visible: PackId | null;
  keep: <F extends UiFormat>(
    packId: PackId,
    format: F,
    value: ResultOf[F],
    toastId?: number | null,
  ) => void;
  /** Resultado visto, ou outra exportação do mesmo pack e formato começando. */
  clear: (packId: PackId, format: UiFormat) => void;
  setVisible: (packId: PackId | null) => void;
}

/** Os resultados do pack sem o do formato dado. */
function without(pack: PackResults | undefined, format: UiFormat): PackResults {
  return Object.fromEntries(Object.entries(pack ?? {}).filter(([key]) => key !== format));
}

export const useExportResults = create<ExportResults>()((set, get) => ({
  results: {},
  visible: null,
  keep: <F extends UiFormat>(
    packId: PackId,
    format: F,
    value: ResultOf[F],
    toastId: number | null = null,
  ) => {
    set((state) => {
      const entry: Unseen<F> = { value, toastId };
      // Tira antes de pôr: quem chegou agora vai para o fim.
      const next: PackResults = { ...without(state.results[packId], format), [format]: entry };
      return { results: { ...state.results, [packId]: next } };
    });
  },
  clear: (packId, format) => {
    const current = get().results[packId]?.[format];
    if (!current) return;
    if (current.toastId !== null) dismissToast(current.toastId);
    set((state) => ({
      results: { ...state.results, [packId]: without(state.results[packId], format) },
    }));
  },
  setVisible: (visible) => {
    set({ visible });
  },
}));

/** O resultado ainda não visto deste pack e formato. */
export function useUnseenResult<F extends UiFormat>(packId: PackId, format: F): ResultOf[F] | null {
  return useExportResults((state) => {
    const entry: Unseen<F> | undefined = state.results[packId]?.[format];
    return entry?.value ?? null;
  });
}

/** O formato do resultado não visto mais novo do pack, se houver. */
export function unseenFormat(packId: PackId): UiFormat | null {
  const formats = Object.keys(useExportResults.getState().results[packId] ?? {}) as UiFormat[];
  return formats.at(-1) ?? null;
}
