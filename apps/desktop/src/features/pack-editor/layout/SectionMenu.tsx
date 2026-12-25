/**
 * Menu lateral do pack (SPEC T05; `design/system/components.js` → `sectionMenu`): as 6 seções,
 * com ícone, nome em pixel e contador numa linha só; a descrição fica na dica e na descrição
 * acessível do item (ADR-0160). Seção sem página registrada aparece desabilitada, com o motivo
 * no lugar da descrição. Recolhido (`compact`, página de descoberta da P1-09; ESTRUTURA N6): só
 * os ícones, com nome e descrição na dica.
 */
import { Link } from '@tanstack/react-router';
import { useId } from 'react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../../components/ui/icon';
import { Tooltip } from '../../../components/ui/tooltip';
import { cn } from '../../../lib/cn';
import type { PackId } from '../../../lib/ipc/bindings';
import {
  PACK_SECTIONS,
  sectionPage,
  type PackSection,
  type SectionCount,
  type SectionPage,
} from '../sections';

export interface SectionMenuProps {
  packId: PackId;
  compact?: boolean;
}

export function SectionMenu({ packId, compact = false }: SectionMenuProps) {
  const { t } = useTranslation('editor');
  return (
    <nav className={cn('secmenu', compact && 'secmenu--compact')} aria-label={t('secoes.rotulo')}>
      <ul>
        {PACK_SECTIONS.map((section) => (
          <li key={section.id}>
            <SectionItem
              packId={packId}
              section={section}
              page={sectionPage(section.id)}
              compact={compact}
            />
          </li>
        ))}
      </ul>
    </nav>
  );
}

interface SectionItemProps {
  packId: PackId;
  section: PackSection;
  page: SectionPage | undefined;
  compact: boolean;
}

function SectionItem({ packId, section, page, compact }: SectionItemProps) {
  const { t } = useTranslation('editor');
  // A lista de seções é fixa: o hook do contador é chamado sempre na mesma ordem.
  const count = (page?.useCount ?? noCount)(packId);
  const name = t(`secoes.${section.id}.nome`);
  const hint = page ? t(`secoes.${section.id}.desc`) : t('secoes.indisponivel');
  const hintId = useId();
  const className = cn('secmenu__item', section.ai && 'secmenu__item--ai');

  const content = compact ? (
    <>
      <Icon icon={section.icon} />
      {count && count.value > 0 ? (
        <span className={`secmenu__dot secmenu__dot--${count.kind}`} aria-hidden="true" />
      ) : null}
      <span className="sr-only">
        {name}
        {count ? `, ${count.label}` : ''}
      </span>
    </>
  ) : (
    <>
      <Icon icon={section.icon} />
      <span className="secmenu__name">{name}</span>
      {count ? (
        <span
          className={cn('count', count.kind !== 'neutral' && `count--${count.kind}`)}
          aria-label={count.label}
        >
          {count.value}
        </span>
      ) : null}
    </>
  );

  // No menu aberto a descrição está sempre ligada ao item, com a dica aberta ou fechada.
  const describedBy = compact ? {} : { 'aria-describedby': hintId };
  const item = page ? (
    <Link
      to={page.to}
      params={{ packId }}
      className={className}
      activeProps={{ 'aria-current': 'page' }}
      {...describedBy}
    >
      {content}
    </Link>
  ) : (
    <button
      type="button"
      className={cn(className, 'is-unavailable')}
      aria-disabled="true"
      {...describedBy}
    >
      {content}
    </button>
  );
  if (compact) return <Tooltip content={`${name}: ${hint}`}>{item}</Tooltip>;
  return (
    <>
      <Tooltip content={hint} side="right">
        {item}
      </Tooltip>
      <span id={hintId} hidden>
        {hint}
      </span>
    </>
  );
}

function noCount(): SectionCount | null {
  return null;
}
