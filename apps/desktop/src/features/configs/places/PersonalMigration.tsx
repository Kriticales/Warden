/**
 * A migração das configs pessoais (ADR-0067): quando o pack aberto ainda leva o `options.txt`
 * (ou outra preferência pessoal), o Warden avisa ao abrir o pack, numa faixa logo abaixo do
 * cabeçalho (não bloqueia o resto do pack; aparece em Mods, onde o pack abre, e em Configs), e
 * pergunta antes de mexer. Nada some sem o dono ver:
 *
 * - **Tirar do pack e guardar aqui**: a cópia fica guardada neste computador (a do teste local,
 *   se houver; senão a do pack) e o arquivo sai do pack;
 * - **Manter no pack**: o arquivo deixa de ser pessoal e continua indo para os jogadores;
 * - **Agora não**: pergunta de novo na próxima vez que o pack abrir.
 */
import { useLocation } from '@tanstack/react-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { showToast } from '../../../components/ui/toast';
import type { PackId } from '../../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../../lib/ipc/errors';
import { useKeepPersonalOut, usePersonalInPack, useUnmarkPersonal } from './api';

/** Packs em que a pessoa escolheu "Agora não" nesta abertura do app. */
const postponed = new Set<PackId>();

/** Só na abertura do pack (Mods) e em Configs: nas outras seções a faixa tiraria espaço. */
function shownHere(pathname: string): boolean {
  return /\/(mods|configs)\/?$/.test(pathname);
}

export function PersonalMigration({ packId }: { packId: PackId }) {
  const { t } = useTranslation('configs');
  const here = useLocation({ select: (location) => shownHere(location.pathname) });
  const keepOut = useKeepPersonalOut(packId);
  const unmark = useUnmarkPersonal(packId);
  const [later, setLater] = useState(() => postponed.has(packId));
  // Só a consulta pequena, e só onde a faixa aparece: comparar todas as configs a cada pack aberto
  // atrasaria a lista de Mods.
  const inPack = usePersonalInPack(packId, here && !later);
  const paths = inPack.data ?? [];
  const open = here && !later && paths.length > 0;
  const busy = keepOut.isPending || unmark.isPending;

  const postpone = () => {
    postponed.add(packId);
    setLater(true);
  };

  if (!open) return null;
  return (
    <section className="pack-migrate" aria-labelledby="pack-migrate-title">
      <Alert
        kind="warn"
        title={
          <span id="pack-migrate-title">
            {t('migracao.titulo', { count: paths.length, arquivos: paths[0] ?? '' })}
          </span>
        }
        actionsBelow
        actions={
          <>
            <Button
              size="sm"
              variant="primary"
              disabled={busy}
              loading={keepOut.isPending}
              onClick={() => {
                keepOut.mutate(paths, {
                  onSuccess: (removed) => {
                    showToast({ kind: 'ok', title: t('migracao.feitoToast', { count: removed }) });
                  },
                });
              }}
            >
              {t('migracao.tirar')}
            </Button>
            <Button
              size="sm"
              disabled={busy}
              loading={unmark.isPending}
              onClick={() => {
                void Promise.all(paths.map((path) => unmark.mutateAsync(path))).catch(
                  (error: unknown) => {
                    // A faixa continua, para tentar de novo.
                    showToast({ kind: 'danger', title: appErrorMessage(toAppError(error)) });
                  },
                );
              }}
            >
              {t('migracao.manter')}
            </Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={postpone}>
              {t('migracao.depois')}
            </Button>
          </>
        }
      >
        <p>
          {t('migracao.texto')} <span className="t-mono">{paths.join(', ')}</span>.
        </p>
        <p className="t-2">{t('migracao.nada')}</p>
      </Alert>
    </section>
  );
}
