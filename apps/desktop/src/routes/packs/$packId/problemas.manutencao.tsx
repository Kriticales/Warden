import { createFileRoute } from '@tanstack/react-router';

import { MaintenancePage } from '../../../features/maintenance/MaintenancePage';

/** Problemas › Manutenção dos mods (SPEC T29). */
export const Route = createFileRoute('/packs/$packId/problemas/manutencao')({
  component: MaintenanceRoute,
});

function MaintenanceRoute() {
  const { packId } = Route.useParams();
  return <MaintenancePage packId={packId} />;
}
