/**
 * "1. Antes de exportar" (SPEC T19): higiene (a mesma de T04, com Revisar e limpar), erros do
 * diagnóstico (quando a D-01 informar) e alterações não salvas.
 */
import { CircleCheck, CircleX, TriangleAlert, type LucideIcon } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import type { PackId, Preflight } from '../../../lib/ipc/bindings';
import { HygieneCleanupDialog } from '../../packs/components/HygieneCleanupDialog';

const LINE: Record<'ok' | 'bad' | 'warn', { className: string; icon: LucideIcon }> = {
  ok: { className: 'is-ok', icon: CircleCheck },
  bad: { className: 'is-bad', icon: CircleX },
  warn: { className: 'is-warn', icon: TriangleAlert },
};

function Line({ kind, children }: { kind: keyof typeof LINE; children: ReactNode }) {
  const { className, icon } = LINE[kind];
  return (
    <li className={className}>
      <Icon icon={icon} />
      <span>{children}</span>
    </li>
  );
}

export function PreflightPanel({
  packId,
  preflight,
  readOnly,
}: {
  packId: PackId;
  preflight: Preflight;
  readOnly: boolean;
}) {
  const { t } = useTranslation('exportar');
  const [cleaning, setCleaning] = useState(false);
  const hygiene = preflight.hygiene;
  const errors = preflight.diagnosticErrors;

  return (
    <section className="panel" aria-labelledby="ex-antes">
      <h2 className="panel__title panel__title--sans" id="ex-antes">
        {t('antes.titulo')}
      </h2>
      <ul className="checklist mt-3">
        {hygiene.length === 0 ? (
          <Line kind="ok">{t('antes.higieneOk')}</Line>
        ) : (
          <Line kind="bad">
            {t('antes.higiene', { count: hygiene.length })}{' '}
            {readOnly ? null : (
              <Button
                variant="link"
                onClick={() => {
                  setCleaning(true);
                }}
              >
                {t('antes.revisar')}
              </Button>
            )}
          </Line>
        )}
        {errors !== null && errors > 0 ? (
          <Line kind="bad">{t('antes.erros', { count: errors })}</Line>
        ) : null}
        {preflight.unsavedChanges ? (
          <Line kind="warn">{t('antes.naoSalvas')}</Line>
        ) : (
          <Line kind="ok">{t('antes.salvas')}</Line>
        )}
      </ul>
      <HygieneCleanupDialog
        packId={packId}
        items={hygiene}
        open={cleaning}
        errorPosition="below"
        onClose={() => {
          setCleaning(false);
        }}
      />
    </section>
  );
}
