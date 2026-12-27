/**
 * Um material repetido (`dupMaterial` do design system): quantos mods o têm, a lista recolhida
 * com o ID de cada item, como o Warden sabe disso e o que fazer.
 */
import { Box, Boxes, Check, Info, Merge, Pickaxe, Plus, ScanSearch } from 'lucide-react';
import { useId } from 'react';
import { Trans, useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { cn } from '../../../lib/cn';
import type {
  DuplicatesReport,
  MaterialMod,
  RepeatedMaterial,
  UnifierRef,
} from '../../../lib/ipc/bindings';
import { oreOwnersText, solvedText, suggestionText, summaryText } from './text';

export interface MaterialCardProps {
  material: RepeatedMaterial;
  report: DuplicatesReport;
  /** A lista de mods começa aberta. */
  open: boolean;
  onAdd: (unifier: UnifierRef) => void;
}

export function MaterialCard({ material, report, open, onAdd }: MaterialCardProps) {
  const { t } = useTranslation('itensRepetidos');
  const titleId = useId();
  const { solution, approximate } = report;
  const solvedBy = material.unified && solution.type === 'installed' ? solution.unifier : null;
  const look = solvedBy
    ? 'solved'
    : approximate
      ? 'legacy'
      : material.oreMods > 1
        ? 'ore'
        : 'items';
  return (
    <li className={cn('dup', `dup--${look}`)} aria-labelledby={titleId}>
      <div className="dup__head">
        <span className="dup__icon" aria-hidden="true">
          <Icon icon={Boxes} />
        </span>
        <h3 className="dup__name" id={titleId}>
          {material.name}
        </h3>
        {solvedBy ? (
          <span className="tag tag--ok">
            <Icon icon={Check} size="sm" />
            {t('unificadoPor', { nome: solvedBy.name })}
          </span>
        ) : (
          <span className="badge badge--info">
            <Icon icon={Info} size="sm" />
            {t('conselho')}
          </span>
        )}
      </div>
      <p className="dup__sum">{summaryText(t, material, approximate)}</p>
      <details className="disclosure dup__mods" open={open}>
        <summary>{t('verMods', { count: material.mods.length })}</summary>
        <ul>
          {material.mods.map((mod) => (
            <ModRow key={mod.namespace} mod={mod} />
          ))}
        </ul>
      </details>
      <p className="dup__ev">
        <Icon icon={ScanSearch} size="sm" />
        <span>
          <b>{t('comoSabemos')}</b> <Evidence material={material} approximate={approximate} />
        </span>
      </p>
      {solvedBy ? (
        <div className="dup__fix dup__fix--done">
          <span className="dup__fixtxt">
            <Icon icon={Merge} size="sm" />
            <span>{solvedText(t, material, solvedBy.id === 'almostunified')}</span>
          </span>
        </div>
      ) : solution.type === 'suggested' ? (
        <div className="dup__fix">
          <span className="dup__fixtxt">
            <Icon icon={Merge} size="sm" />
            <span>
              <b>
                {approximate ? t('sugestaoAntiga', { minecraft: report.minecraft }) : t('sugestao')}
              </b>{' '}
              {suggestionText(t, material, {
                name: solution.unifier.name,
                approximate,
                oreStays: solution.ore === 'unsupported',
              })}
            </span>
          </span>
          <Button
            size="sm"
            icon={Plus}
            onClick={() => {
              onAdd(solution.unifier);
            }}
          >
            {t('solucao.adicionar', { nome: solution.unifier.name })}
          </Button>
        </div>
      ) : null}
    </li>
  );
}

/** Um mod, o ID do item (o arquivo do jar na dica) e se ele gera o minério. */
function ModRow({ mod }: { mod: MaterialMod }) {
  const { t } = useTranslation('itensRepetidos');
  return (
    <li>
      <span className="dup__mod">{mod.name}</span>
      <span className="dup__id" title={mod.file ?? undefined}>
        {mod.itemId}
      </span>
      {mod.ore ? (
        <span className="tag tag--plain" title={mod.oreFile ?? undefined}>
          <Icon icon={Pickaxe} size="sm" />
          {t(mod.ore === 'certain' ? 'geraMinerio' : 'geraMinerioProvavel')}
        </span>
      ) : (
        <span className="tag tag--plain">
          <Icon icon={Box} size="sm" />
          {t('soItem')}
        </span>
      )}
    </li>
  );
}

const CODE = { c: <span className="t-mono" /> };

function Evidence({ material, approximate }: { material: RepeatedMaterial; approximate: boolean }) {
  const { t } = useTranslation('itensRepetidos');
  const { evidence, oreFolder } = material;
  const owners = material.mods.filter((mod) => mod.oreFile !== null);
  const names = oreOwnersText(t, owners);
  const folder =
    owners.length > 0 && (material.oreMods > 1 || evidence.type === 'ore') ? oreFolder : null;
  return (
    <>
      {evidence.type === 'tag' ? (
        <Trans
          t={t}
          i18nKey="evidencia.tag"
          count={evidence.mods}
          values={{ tags: evidence.tags.join(', ') }}
          components={CODE}
        />
      ) : evidence.type === 'name' ? (
        <Trans
          t={t}
          i18nKey={approximate ? 'evidencia.nomeIdioma' : 'evidencia.nome'}
          count={evidence.mods}
          values={{ nome: evidence.name }}
          components={CODE}
        />
      ) : null}
      {folder !== null ? (
        <>
          {evidence.type === 'ore' ? null : '; '}
          {names === null ? (
            <Trans
              t={t}
              i18nKey="evidencia.minerioMuitos"
              values={{ pasta: folder, total: owners.length }}
              components={CODE}
            />
          ) : (
            <Trans
              t={t}
              i18nKey="evidencia.minerio"
              values={{ pasta: folder, mods: names }}
              components={CODE}
            />
          )}
        </>
      ) : null}
      {` · ${t(`evidencia.${material.confidence}`)}`}
    </>
  );
}
