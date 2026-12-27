import { createFileRoute, Outlet, useChildMatches } from '@tanstack/react-router';

import { ProblemsPage } from '../../../features/diagnostics/ProblemsPage';

/**
 * Seção Problemas do pack (SPEC T14; ESTRUTURA §13: "Saúde do pack, problemas e travamentos").
 * As páginas de detalhe (rotas filhas, como `problemas.manutencao.tsx`) ocupam a seção.
 */
export const Route = createFileRoute('/packs/$packId/problemas')({
  component: ProblemsRoute,
});

function ProblemsRoute() {
  const { packId } = Route.useParams();
  const detail = useChildMatches({ select: (matches) => matches.length > 0 });
  return detail ? <Outlet /> : <ProblemsPage packId={packId} />;
}
