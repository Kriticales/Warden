/**
 * O botão **Tirar do pack…** da faixa do editor e do painel Detalhes. Com alterações não salvas no
 * arquivo, ele explica que é preciso salvar antes: o que foi digitado ficaria sem lugar.
 */
import { PackageMinus } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Tooltip } from '../../../components/ui/tooltip';
import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { baseName } from '../model';
import type { PlaceActions } from './actions';

export interface TakeOutButtonProps {
  file: PlacedConfig;
  /** O editor tem alterações não salvas deste arquivo. */
  dirty: boolean;
  actions: PlaceActions;
}

export function TakeOutButton({ file, dirty, actions }: TakeOutButtonProps) {
  const { t } = useTranslation('configs');
  const button = (
    <Button
      size="sm"
      variant="ghost"
      icon={PackageMinus}
      aria-disabled={dirty ? true : undefined}
      onClick={() => {
        if (!dirty) actions.takeOut([file]);
      }}
    >
      {t('tirar.acao')}
    </Button>
  );
  return dirty ? (
    <Tooltip content={t('tirar.salveAntes', { arquivo: baseName(file.path) })}>{button}</Tooltip>
  ) : (
    button
  );
}
