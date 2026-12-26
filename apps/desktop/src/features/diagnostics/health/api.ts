/**
 * Chamadas da saúde do pack (ARCHITECTURE §4.1, domínio `health`; ROADMAP D-08): a nota do pack
 * agora (topo de Problemas) e as últimas notas guardadas (coluna Saúde de Meus packs).
 *
 * A nota do pack fica sob a área `inventory` (mudar o pack a invalida) e leva na chave o que ela
 * usa e muda sem `pack-changed`: o relatório do pré-teste (verificação nova, "Ignorar neste
 * pack") e os travamentos (fim de um teste, travamentos apagados). Cada cálculo grava a nota em
 * `packs.json`, por isso invalida a lista de Meus packs: a linha do pack nunca fica com outra
 * nota.
 */
import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from '@tanstack/react-query';

import {
  commands,
  type DiagnosticsReport,
  type HealthScore,
  type HealthSummary,
  type PackId,
} from '../../../lib/ipc/bindings';
import { queryKeys } from '../../../lib/ipc/keys';
import { unwrap } from '../../../lib/ipc/result';
import { diagnosticsKeys } from '../api';
import { crashesKeys } from '../crashes/api';

export const healthKeys = {
  /** A nota de um pack (o resto da chave diz de que relatório e travamentos ela é). */
  pack: (packId: PackId) => [...queryKeys.packArea(packId, 'inventory'), 'health'] as const,
  /** As últimas notas guardadas (sob `['packs']`, que o fim de um teste invalida). */
  list: ['packs', 'health'] as const,
};

/**
 * O que a nota usa do relatório: quando foi verificado e o que está ignorado (`nunca`: sem
 * relatório; `lendo`: ainda lendo).
 */
export function reportStamp(report: DiagnosticsReport | null | undefined): string {
  if (report === undefined) return 'lendo';
  if (report === null) return 'nunca';
  const ignored = report.findings.filter((entry) => entry.ignored).map((entry) => entry.id);
  return `${String(report.checkedAtMs)}|${ignored.join('\n')}`;
}

/** A consulta da nota: a mesma na tela e na releitura depois de ignorar um motivo. */
function packHealthQuery(
  queryClient: QueryClient,
  packId: PackId,
  report: DiagnosticsReport | null | undefined,
  crashesAt: number | undefined,
) {
  return queryOptions({
    queryKey: [...healthKeys.pack(packId), reportStamp(report), crashesAt] as const,
    queryFn: async () => {
      const health = unwrap(await commands.healthGet(packId));
      void queryClient.invalidateQueries({ queryKey: healthKeys.list });
      return health;
    },
    staleTime: 0,
  });
}

/**
 * A nota do pack agora (`null`: nunca verificado). `crashesAt` é a última leitura dos
 * travamentos (`undefined`: ainda lendo; a nota espera, para não calcular duas vezes).
 */
export function usePackHealth(
  packId: PackId,
  report: DiagnosticsReport | null | undefined,
  crashesAt: number | undefined,
) {
  const queryClient = useQueryClient();
  return useQuery({
    ...packHealthQuery(queryClient, packId, report, crashesAt),
    enabled: report !== undefined && crashesAt !== undefined,
    // Relatório novo muda a chave: a nota anterior fica na tela até a nova chegar.
    placeholderData: keepPreviousData,
  });
}

/**
 * Ignora um motivo de "O que tirou pontos" neste pack (ou volta a contá-lo) e relê a nota, com as
 * notas de antes e de depois. É o comando do "Ignorar neste pack" dos achados; a releitura é
 * daqui porque "sem versão nova" não é achado: o relatório não muda, nem a chave da nota.
 *
 * Um de cada vez por pack (`scope`): o Desfazer do aviso rápido pode chegar durante outro clique.
 */
export function useIgnoreReason(packId: PackId) {
  const queryClient = useQueryClient();
  // Lido do cache na hora, e não da tela: o Desfazer funciona depois de sair de Problemas.
  const query = (report: DiagnosticsReport | null | undefined) => {
    const crashes = queryClient.getQueryState(crashesKeys.list(packId));
    return packHealthQuery(
      queryClient,
      packId,
      report,
      crashes === undefined || crashes.status === 'pending' ? undefined : crashes.dataUpdatedAt,
    );
  };
  return useMutation({
    scope: { id: `saude-ignorar:${packId}` },
    mutationFn: async ({
      id,
      ignored,
    }: {
      id: string;
      ignored: boolean;
    }): Promise<{ before: HealthScore | null; after: HealthScore | null }> => {
      const reportKey = diagnosticsKeys.report(packId);
      const shown = query(queryClient.getQueryData<DiagnosticsReport | null>(reportKey));
      const before = queryClient.getQueryData(shown.queryKey) ?? null;
      const report = unwrap(await commands.diagnosticsIgnore(packId, id, ignored));
      const next = query(report);
      // Uma leitura já em andamento pode ter começado antes da gravação.
      await queryClient.cancelQueries({ queryKey: next.queryKey, exact: true });
      // As notas guardadas de outras chaves são de antes desta gravação, e a chave não diz o que
      // está ignorado fora do relatório: sem isto, o relatório novo poderia trazer uma nota velha.
      queryClient.removeQueries({ queryKey: healthKeys.pack(packId), type: 'inactive' });
      queryClient.setQueryData<DiagnosticsReport | null>(reportKey, report);
      // A gravação já deu certo: se a releitura falhar, o erro aparece no cartão, com "Tentar de
      // novo", e o aviso rápido sai sem as notas.
      const after = await queryClient.query(next).catch(() => null);
      return { before, after };
    },
  });
}

/** As últimas notas guardadas, por pack. */
export function useHealthList() {
  return useQuery({
    queryKey: healthKeys.list,
    queryFn: async () => {
      const list = await commands.healthList();
      return new Map<PackId, HealthSummary>(list.map((entry) => [entry.packId, entry.health]));
    },
    staleTime: 0,
  });
}
