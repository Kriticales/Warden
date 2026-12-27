/**
 * `.warden/mods.toml` ilegível (SPEC T31): a lista e os detalhes funcionam sem as notas e os
 * grupos, com o aviso e "Ver detalhes".
 */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogContent } from '../../../components/ui/dialog';
import type { Annotations } from '../../../lib/ipc/bindings';

export interface UnreadableProps {
  annotations: Annotations;
  /** Na lista (aviso curto) ou nos detalhes do mod (com a linha do erro). */
  place: 'list' | 'details';
}

export function Unreadable({ annotations, place }: UnreadableProps) {
  const { t } = useTranslation('notasEGrupos');
  const [open, setOpen] = useState(false);
  const line = annotations.errorLine;
  const where = line === null ? t('ilegivel.detalhe') : t('ilegivel.detalheLinha', { linha: line });
  return (
    <>
      <Alert
        kind="warn"
        compact={place === 'list'}
        actionsBelow={place === 'details'}
        className={place === 'list' ? 'mods-banner' : undefined}
        title={t('ilegivel.titulo')}
        actions={
          <Button
            size="sm"
            onClick={() => {
              setOpen(true);
            }}
          >
            {t('ilegivel.ver')}
          </Button>
        }
      >
        <div className="alert__text">{place === 'list' ? t('ilegivel.lista') : where}</div>
      </Alert>
      <Dialog open={open} onOpenChange={setOpen}>
        {open ? (
          <DialogContent title={t('ilegivel.titulo')}>
            <pre className="errpanel__pre">{annotations.error}</pre>
          </DialogContent>
        ) : null}
      </Dialog>
    </>
  );
}
