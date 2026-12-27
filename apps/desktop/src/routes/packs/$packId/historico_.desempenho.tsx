import { createFileRoute } from '@tanstack/react-router';

import { PerfHistoryPage } from '../../../features/versioning/perf-history/PerfHistoryPage';

/**
 * Desempenho entre versões (SPEC T33), página de detalhe do Histórico. O `_` no nome do arquivo
 * mantém o endereço `historico/desempenho` sem a página nascer dentro da do Histórico.
 */
export const Route = createFileRoute('/packs/$packId/historico_/desempenho')({
  component: PerfHistoryRoute,
});

function PerfHistoryRoute() {
  const { packId } = Route.useParams();
  return <PerfHistoryPage packId={packId} />;
}
