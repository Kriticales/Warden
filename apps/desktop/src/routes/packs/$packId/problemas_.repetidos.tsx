import { createFileRoute } from '@tanstack/react-router';

import { DuplicatesPage } from '../../../features/diagnostics/duplicates/DuplicatesPage';

/**
 * Página "Itens repetidos entre mods", dentro de Problemas (SPEC T32). O `_` do nome do arquivo
 * tira a página de dentro da seção Problemas, que não tem `<Outlet>`; o endereço é
 * `/packs/<id>/problemas/repetidos`, e o menu continua marcando Problemas.
 */
export const Route = createFileRoute('/packs/$packId/problemas_/repetidos')({
  component: DuplicatesRoute,
});

function DuplicatesRoute() {
  const { packId } = Route.useParams();
  return <DuplicatesPage packId={packId} />;
}
