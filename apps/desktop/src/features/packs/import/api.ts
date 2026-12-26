/**
 * Dados de Importar modpack (SPEC T24; ARCHITECTURE §12.2): a leitura do modpack
 * (`import_analyze`, que devolve o resumo e o token do plano guardado no Rust), a importação
 * (`import_apply`) e o descarte do plano (`import_discard`).
 *
 * Regra do disco como verdade: a importação cria um pack, então invalida a lista de Meus packs e
 * tudo o que é de pack (contagens, cabeçalho, perfis do teste).
 *
 * Os itens para revisar do pack importado (`import_review`) ficam sob a área `inventory` do
 * pack: quando o inventário muda (um item sai do pack), a contagem é relida.
 */
import { useQuery } from '@tanstack/react-query';

import { useOperations } from '../../../app/tasks/useOperations';
import {
  commands,
  type ImportAnalysis,
  type ImportApply,
  type OperationSnapshot,
  type PackId,
} from '../../../lib/ipc/bindings';
import { cancellable } from '../../../lib/ipc/channel';
import { queryKeys } from '../../../lib/ipc/keys';
import { commandQuery, useCommandMutation } from '../../../lib/ipc/query';
import { unwrap } from '../../../lib/ipc/result';
import { packsKeys } from '../api';

/** Tipo da operação de `import_analyze` (`OperationKind` no Rust). */
export const ANALYZE_OPERATION = 'import.analyze';

export const importKeys = {
  analysis: (origin: string) => ['import', 'analysis', origin] as const,
  /** Os itens para revisar de um pack importado. */
  review: (packId: PackId) =>
    [...queryKeys.packArea(packId, 'inventory'), 'import', 'review'] as const,
};

/**
 * Lê o modpack. Quando `signal` aborta (a página fechou), a leitura é cancelada no Rust; se ela
 * já tinha terminado, o plano que chega não é de nenhuma tela e é descartado aqui.
 */
async function readModpack(origin: string, signal: AbortSignal): Promise<ImportAnalysis> {
  const analysis = unwrap(
    await cancellable(signal, (channel) => commands.importAnalyze(origin, channel)),
  );
  if (signal.aborted) discardPlan(analysis.token);
  return analysis;
}

/**
 * A leitura do modpack. Cada leitura guarda um plano novo no Rust: não relê sozinha (foco da
 * janela, remontagem) e some do cache ao sair da página (quem usa descarta o token). Sair no
 * meio da leitura a cancela.
 */
export function useImportAnalysis(origin: string) {
  return useQuery({
    queryKey: importKeys.analysis(origin),
    queryFn: ({ signal }) => readModpack(origin, signal),
    staleTime: Infinity,
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
}

/** Esquece o plano guardado no Rust (e a cópia de staging do zip da CurseForge). */
export function discardPlan(token: string) {
  void commands.importDiscard(token);
}

export function useImportApply() {
  return useCommandMutation(
    ({ token, request }: { token: string; request: ImportApply }) =>
      commands.importApply(token, request),
    { invalidates: [packsKeys.list, ['pack']] },
  );
}

/** A leitura em andamento, vista pela gaveta de Tarefas (para o progresso). */
export function useRunningAnalysis(): OperationSnapshot | null {
  const operations = useOperations();
  return (
    operations.data?.find(
      (operation) => operation.kind === ANALYZE_OPERATION && operation.finishedAtMs === null,
    ) ?? null
  );
}

/** Os itens que a importação marcou para revisar (`null`: nada a revisar). */
export function useImportReview(packId: PackId) {
  return useQuery(commandQuery(importKeys.review(packId), () => commands.importReview(packId)));
}

/** "Já revisei": esconde o aviso deste pack. */
export function useImportReviewDone(packId: PackId) {
  return useCommandMutation(() => commands.importReviewDone(packId), {
    invalidates: [importKeys.review(packId)],
  });
}
