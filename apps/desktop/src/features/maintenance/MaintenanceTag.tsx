/**
 * Marca de manutenção (DESIGN-SYSTEM §4.2; `design/system/components.js` → `maintTag`): ícone e
 * texto, ao lado do nome do mod. Na linha da lista (`compact`), abaixo de 1180 px só a palavra
 * curta fica à vista; o texto inteiro continua para o leitor de tela e na dica.
 */
import { ArchiveX, Ban, CalendarClock, CircleMinus, FileX, type LucideIcon } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../components/ui/icon';
import { cn } from '../../lib/cn';
import type { MaintenanceItem } from '../../lib/ipc/bindings';
import { elapsed, platformOf, situationOf, type Situation } from './model';

const LOOK: Record<Situation, { icon: LucideIcon; tone: 'danger' | 'warn' | 'plain' }> = {
  fileRemoved: { icon: FileX, tone: 'danger' },
  projectRemoved: { icon: Ban, tone: 'warn' },
  archived: { icon: ArchiveX, tone: 'warn' },
  abandoned: { icon: ArchiveX, tone: 'warn' },
  stale: { icon: CalendarClock, tone: 'plain' },
  noLatestMinecraft: { icon: CircleMinus, tone: 'plain' },
};

type ManutencaoT = ReturnType<typeof useTranslation<'manutencao'>>['t'];

/** "1 ano e 8 meses", "2 anos". */
function since(t: ManutencaoT, date: string, now: number): string {
  const { years, months } = elapsed(date, now);
  return [
    years > 0 ? t('tempo.ano', { count: years }) : null,
    months > 0 ? t('tempo.mes', { count: months }) : null,
  ]
    .filter((part) => part !== null)
    .join(t('tempo.e'));
}

/** O texto da marca e a palavra curta (`null`: não encurta). */
function markText(
  t: ManutencaoT,
  item: MaintenanceItem,
  situation: Situation,
): { text: string; short: string | null } {
  const curseforge = platformOf(item) === 'curseforge';
  switch (situation) {
    case 'fileRemoved':
      return {
        text: t(curseforge ? 'marca.fileRemovedCurseforge' : 'marca.fileRemovedModrinth'),
        short: t('marca.fileRemovedCurto'),
      };
    case 'projectRemoved':
      return {
        text: t(curseforge ? 'marca.projectRemovedCurseforge' : 'marca.projectRemovedModrinth'),
        short: t('marca.projectRemovedCurto'),
      };
    case 'archived':
      return { text: t('marca.archived'), short: t('marca.archivedCurto') };
    case 'abandoned':
      // Sem palavra curta: "Abandonado" sozinho afirma mais do que se sabe (DESIGN-SYSTEM §4.2).
      return { text: t('marca.abandoned'), short: null };
    case 'stale':
      return {
        text: t('marca.stale', {
          tempo: since(t, item.latestFile ?? '', item.checkedAtMs ?? 0),
        }),
        short: t('marca.staleCurto'),
      };
    case 'noLatestMinecraft':
      return {
        text: t('marca.noLatestMinecraft', {
          versao: item.finding?.finding.params.supported ?? '',
        }),
        short: null,
      };
  }
}

export function MaintenanceTag({
  item,
  compact = false,
}: {
  item: MaintenanceItem;
  compact?: boolean;
}) {
  const { t } = useTranslation('manutencao');
  const situation = situationOf(item);
  if (situation === null) return null;
  const { icon, tone } = LOOK[situation];
  const { text, short } = markText(t, item, situation);
  const shortens =
    compact && short !== null && text.startsWith(short) && text.length > short.length;
  return (
    <span
      className={cn('tag', tone !== 'plain' ? `tag--${tone}` : 'tag--plain', shortens && 'mtag')}
      title={compact ? text : undefined}
    >
      <Icon icon={icon} />
      {shortens ? (
        // Num só elemento: a marca é flexível, e dois filhos ganhariam um espaço a mais.
        <span>
          {short}
          <span className="mtag__rest">{text.slice(short.length)}</span>
        </span>
      ) : (
        text
      )}
    </span>
  );
}
