/**
 * As mudanças entre dois estados do pack, nos mesmos grupos do changelog (SPEC T16 e T17):
 * Minecraft e loader, mods adicionados, removidos, atualizados e ajustados, resource packs e
 * shaders, configs alteradas e notas e grupos. Usada nas alterações não salvas e em "Ver diferenças para o
 * estado atual".
 */
import type { ReactNode } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';

import type { ChangeSet, ItemChange } from '../../../lib/ipc/bindings';
import { loaderName } from '../../packs/lib/pack-list';
import { groupChanges, hasOnlyControlFiles } from '../model';

export interface ChangeListProps {
  changes: ChangeSet;
  /** Quando dado, cada config ganha o botão Descartar (P1). */
  renderConfigAction?: ((path: string) => ReactNode) | undefined;
}

/** "3 notas e 1 grupo novo", ou `null` se não há o que contar. */
function annotationLines(changes: ChangeSet, t: TFunction<'notasEGrupos'>): string | null {
  const counts = changes.annotations;
  if (!counts) return null;
  const notes = counts.notes > 0 ? t('historico.notas', { count: counts.notes }) : null;
  const groups = counts.newGroups > 0 ? t('historico.grupos', { count: counts.newGroups }) : null;
  if (notes && groups) return t('historico.ambos', { notas: notes, grupos: groups });
  return notes ?? groups;
}

export function ChangeList({ changes, renderConfigAction }: ChangeListProps) {
  const { t } = useTranslation('versoes');
  const { t: tNotes } = useTranslation('notasEGrupos');
  const groups = groupChanges(changes);

  if (changes.files.length === 0) {
    return <p className="t-sm t-3">{t('mudancas.semAlteracoes')}</p>;
  }

  const section = (title: string, lines: ReactNode[]) =>
    lines.length === 0 ? null : (
      <div className="changes__group">
        <div className="t-caps t-3">{title}</div>
        <ul className="changes__list">
          {lines.map((line, index) => (
            <li key={index}>{line}</li>
          ))}
        </ul>
      </div>
    );

  const platform: ReactNode[] = [];
  if (changes.minecraft) {
    platform.push(
      t('mudancas.minecraft', {
        de: changes.minecraft.old ?? '?',
        para: changes.minecraft.new ?? '?',
      }),
    );
  }
  for (const loader of changes.loaders) {
    const { old: from, new: to } = loader.change;
    const name = loaderName(loader.loader);
    if (from !== null && to !== null) {
      platform.push(t('mudancas.loaderTroca', { loader: name, de: from, para: to }));
    } else if (to !== null) {
      platform.push(t('mudancas.loaderNovo', { loader: name, para: to }));
    } else if (from !== null) {
      platform.push(t('mudancas.loaderSaiu', { loader: name, de: from }));
    }
  }

  const versioned = (item: ItemChange) => {
    const label = item.new?.label ?? item.old?.label;
    return label ? `${item.name} ${label}` : item.name;
  };
  const updated = (item: ItemChange) =>
    `${item.name} ${item.old?.label ?? '?'} → ${item.new?.label ?? '?'}`;
  const other = (item: ItemChange) => {
    const key = {
      added: 'mudancas.outroAdicionado',
      removed: 'mudancas.outroRemovido',
      updated: 'mudancas.outroAtualizado',
      adjusted: 'mudancas.outroAjustado',
    } as const;
    const name = item.kind === 'updated' ? updated(item) : item.name;
    return t(key[item.kind], { nome: name });
  };

  const configs = groups.configs.map((path) => (
    <span className="changes__config" key={path}>
      <span className="path">{path}</span>
      {renderConfigAction?.(path)}
    </span>
  ));

  const annotations = annotationLines(changes, tNotes);

  const body = [
    section(t('mudancas.plataforma'), platform),
    section(t('mudancas.adicionados'), groups.added.map(versioned)),
    section(t('mudancas.removidos'), groups.removed.map(versioned)),
    section(t('mudancas.atualizados'), groups.updated.map(updated)),
    section(
      t('mudancas.ajustados'),
      groups.adjusted.map((item) => t('mudancas.ajustado', { nome: item.name })),
    ),
    section(t('mudancas.outros'), groups.others.map(other)),
    section(t('mudancas.configs'), configs),
    changes.annotations ? (
      // Só o título quando o que mudou não se conta em notas e grupos novos.
      <div className="changes__group" key="notas">
        <div className="t-caps t-3">{tNotes('historico.titulo')}</div>
        {annotations ? <p>{annotations}</p> : null}
      </div>
    ) : null,
  ].filter((node) => node !== null);

  return (
    <div className="changes">
      {body}
      {hasOnlyControlFiles(changes) ? <p className="t-sm t-3">{t('mudancas.soControle')}</p> : null}
    </div>
  );
}
