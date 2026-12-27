/**
 * Os grupos ao lado do nome, na linha do mod (protótipo `modRow`): até dois e "+N", com os nomes
 * dos outros na dica e para o leitor de tela.
 */
import { useTranslation } from 'react-i18next';

import { Tooltip } from '../../../components/ui/tooltip';
import type { ModGroup } from '../../../lib/ipc/bindings';

const SHOWN = 2;

export function GroupChips({ groups }: { groups: readonly ModGroup[] }) {
  const { t } = useTranslation('notasEGrupos');
  if (groups.length === 0) return null;
  const rest = groups.slice(SHOWN);
  const names = rest.map((group) => group.name).join(', ');
  return (
    <span className="modrow__groups">
      <span className="sr-only">{t('linha.grupos')}</span>
      {groups.slice(0, SHOWN).map((group) => (
        <span key={group.id} className="gchip gchip--sm">
          <span className="gchip__mark" aria-hidden="true" />
          <span className="annot-chipname">{group.name}</span>
        </span>
      ))}
      {rest.length > 0 ? (
        <Tooltip content={names}>
          <span className="gchip gchip--sm gchip--more">
            +{rest.length}
            <span className="sr-only">{t('linha.mais', { count: rest.length, nomes: names })}</span>
          </span>
        </Tooltip>
      ) : null}
    </span>
  );
}
