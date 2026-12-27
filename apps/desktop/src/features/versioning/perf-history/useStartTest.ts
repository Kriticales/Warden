/** Começa um teste a partir da página ou do aviso e vai para a tela do teste. */
import { useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';

import { showToast } from '../../../components/ui/toast';
import type { PackId, TestRequest } from '../../../lib/ipc/bindings';
import { useGame, useTestStore } from '../../test/store';

export function useStartTest(packId: PackId) {
  const start = useTestStore((store) => store.start);
  const game = useGame();
  const navigate = useNavigate();
  const { t } = useTranslation('teste');
  return (request: TestRequest) => {
    if (game && game.packId !== packId) {
      showToast({ kind: 'warn', title: t('botao.outroJogo', { pack: game.packName }) });
      return;
    }
    void navigate({ to: '/packs/$packId/teste', params: { packId }, search: {} });
    // Com o jogo deste pack aberto, a tela do teste já o mostra.
    if (!game) void start(packId, request);
  };
}
