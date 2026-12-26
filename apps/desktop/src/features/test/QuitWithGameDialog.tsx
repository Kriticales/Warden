/**
 * Fechar o Warden com algo em andamento (SPEC T13 "Regras"). Montado uma vez na raiz do app,
 * junto com a ligação do `game-state`.
 *
 * - Com o jogo aberto (CA-T13-07), a janela não fecha sozinha (o Rust segura e emite
 *   `game-quit-requested`); aqui o usuário confirma, o Warden para o jogo, grava a sessão e fecha.
 * - Com uma gravação em curso (CA-T13-17), o Rust espera e fecha sozinho; aqui só aparece a
 *   situação (`quit-waiting`) e, se demorar, a pergunta "Fechar mesmo assim".
 *
 * Com uma config não salva, a pergunta dela vem antes; o pedido de fechar é repetido depois.
 */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../components/common/ConfirmDialog';
import { LoadingState } from '../../components/common/LoadingState';
import { AlertDialog, AlertDialogContent } from '../../components/ui/alert-dialog';
import { events, type GameState, type QuitPhase } from '../../lib/ipc/bindings';
import { useTauriEvent } from '../../lib/ipc/events';
import { isCloseHeld } from '../configs/closing';
import { forceQuit, holdQuit, quitWithGame, useGameStateSync } from './api';

export function TestRootHooks() {
  useGameStateSync();
  const { t } = useTranslation('teste');
  const [game, setGame] = useState<GameState | null>(null);
  const [waiting, setWaiting] = useState<Exclude<QuitPhase, 'done'> | null>(null);
  useTauriEvent(events.gameQuitRequested, (request) => {
    if (!isCloseHeld()) setGame(request.game);
  });
  useTauriEvent(events.quitWaiting, ({ phase }) => {
    if (phase === 'done') {
      setWaiting(null);
      return;
    }
    if (isCloseHeld()) {
      void holdQuit();
      return;
    }
    setGame(null);
    setWaiting(phase);
  });
  return (
    <>
      <ConfirmDialog
        open={game !== null}
        onOpenChange={(open) => {
          if (!open) setGame(null);
        }}
        title={t('fechar.titulo')}
        description={t('fechar.texto', { pack: game?.packName ?? '' })}
        confirmLabel={t('fechar.confirmar')}
        confirmingLabel={t('fechar.fechando')}
        cancelLabel={t('fechar.continuar')}
        onConfirm={quitWithGame}
      />
      <ConfirmDialog
        open={waiting === 'overdue'}
        onOpenChange={(open) => {
          // Continuar esperando: o Rust não parou de esperar.
          if (!open) setWaiting((current) => (current === 'overdue' ? 'writing' : current));
        }}
        title={t('fechar.demorando.titulo')}
        description={t('fechar.demorando.texto')}
        confirmLabel={t('fechar.demorando.confirmar')}
        confirmingLabel={t('fechar.demorando.fechando')}
        cancelLabel={t('fechar.demorando.esperar')}
        onConfirm={forceQuit}
      />
      <WaitingDialog phase={waiting} />
    </>
  );
}

/** O aviso da espera. Sem botão: não há o que decidir até a gravação demorar. */
function WaitingDialog({ phase }: { phase: Exclude<QuitPhase, 'done'> | null }) {
  const { t } = useTranslation('teste');
  const text = phase === 'stopping' ? 'parando' : 'gravando';
  return (
    <AlertDialog open={phase === 'writing' || phase === 'stopping'}>
      <AlertDialogContent
        title={t(`fechar.${text}.titulo`)}
        description={t(`fechar.${text}.texto`)}
        footer={<LoadingState inline label={t(`fechar.${text}.andamento`)} />}
      />
    </AlertDialog>
  );
}
