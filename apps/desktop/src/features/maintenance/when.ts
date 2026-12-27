/** Os textos de data da manutenção: "hoje, às 14:02", "ontem, às 21:40", "em 01/10/2026, às …". */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { dayRelation, formatDate, formatTime } from '../../lib/format';

/** "Quando" uma plataforma respondeu, em relação ao momento em que a tela foi aberta. */
export function useWhen(): (ms: number) => string {
  const { t } = useTranslation('manutencao');
  const [openedAt] = useState(() => Date.now());
  return (ms) => {
    const hora = formatTime(ms);
    // Uma verificação feita depois de a tela abrir, já no dia seguinte, também é "hoje".
    const relation = dayRelation(ms, Math.max(openedAt, ms));
    if (relation === 'today') return t('quando.hoje', { hora });
    if (relation === 'yesterday') return t('quando.ontem', { hora });
    return t('quando.outro', { data: formatDate(ms), hora });
  };
}
