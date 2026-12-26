/**
 * Menu lateral do pack (SPEC T05; `design/system/components.js` → `sectionMenu`): as 6 seções e,
 * logo abaixo de Mods, a Loja de mods, que abre a tela Adicionar ao pack (ADR-0201). Cada item
 * tem ícone, nome em pixel e contador numa linha só; a descrição fica na dica e na descrição
 * acessível do item (ADR-0160). Seção sem página registrada aparece desabilitada, com o motivo
 * no lugar da descrição. O menu fica aberto em todas as telas do pack.
 */
import { Link, type LinkProps } from '@tanstack/react-router';
import type { LucideIcon } from 'lucide-react';
import { Fragment, useId } from 'react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../../components/ui/icon';
import { Tooltip } from '../../../components/ui/tooltip';
import { cn } from '../../../lib/cn';
import type { PackId } from '../../../lib/ipc/bindings';
import {
  PACK_SECTIONS,
  sectionPage,
  STORE_ENTRY,
  type PackSection,
  type SectionCount,
  type SectionPage,
} from '../sections';

export function SectionMenu({ packId }: { packId: PackId }) {
  const { t } = useTranslation('editor');
  return (
    <nav className="secmenu" aria-label={t('secoes.rotulo')}>
      <ul>
        {PACK_SECTIONS.map((section) => (
          <Fragment key={section.id}>
            <li>
              <SectionItem packId={packId} section={section} page={sectionPage(section.id)} />
            </li>
            {section.id === STORE_ENTRY.after ? (
              <li>
                <MenuItem
                  packId={packId}
                  to={STORE_ENTRY.to}
                  icon={STORE_ENTRY.icon}
                  name={t('secoes.loja.nome')}
                  hint={t('secoes.loja.desc')}
                />
              </li>
            ) : null}
          </Fragment>
        ))}
      </ul>
    </nav>
  );
}

interface SectionItemProps {
  packId: PackId;
  section: PackSection;
  page: SectionPage | undefined;
}

function SectionItem({ packId, section, page }: SectionItemProps) {
  const { t } = useTranslation('editor');
  // A lista de seções é fixa: o hook do contador é chamado sempre na mesma ordem.
  const count = (page?.useCount ?? noCount)(packId);
  return (
    <MenuItem
      packId={packId}
      to={page?.to}
      icon={section.icon}
      name={t(`secoes.${section.id}.nome`)}
      hint={page ? t(`secoes.${section.id}.desc`) : t('secoes.indisponivel')}
      count={count}
      ai={section.ai}
    />
  );
}

interface MenuItemProps {
  packId: PackId;
  /** Rota do item; sem ela, o item aparece desabilitado. */
  to: NonNullable<LinkProps['to']> | undefined;
  icon: LucideIcon;
  name: string;
  hint: string;
  count?: SectionCount | null;
  ai?: boolean | undefined;
}

function MenuItem({ packId, to, icon, name, hint, count = null, ai = false }: MenuItemProps) {
  const hintId = useId();
  const className = cn('secmenu__item', ai && 'secmenu__item--ai');
  const content = (
    <>
      <Icon icon={icon} />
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

  // A descrição está sempre ligada ao item, com a dica aberta ou fechada.
  return (
    <>
      <Tooltip content={hint} side="right">
        {to ? (
          <Link
            to={to}
            params={{ packId }}
            className={className}
            activeProps={{ 'aria-current': 'page' }}
            aria-describedby={hintId}
          >
            {content}
          </Link>
        ) : (
          <button
            type="button"
            className={cn(className, 'is-unavailable')}
            aria-disabled="true"
            aria-describedby={hintId}
          >
            {content}
          </button>
        )}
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
