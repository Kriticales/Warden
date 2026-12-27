/**
 * Barra de busca e filtros da lista de Mods (SPEC T06; ADR-0200): numa linha só, a busca, os
 * filtros (caixas de seleção, nunca abas), Limpar filtros quando há algum ligado e, no fim,
 * "Ver como: Lista · Grafo".
 */
import { Search, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import type { InventoryItem, ItemKind, ItemSide, ItemSource } from '../../../lib/ipc/bindings';
import { ViewAs, type ModsView } from '../graph/ViewAs';
import { hasFilters, NO_FILTERS, type ModsFilters } from './model';

const KINDS: readonly ItemKind[] = ['mod', 'resourcePack', 'shader', 'other'];
const SOURCES: readonly ItemSource[] = ['modrinth', 'curseforge', 'url', 'local'];
const SIDES: readonly ItemSide[] = ['both', 'client', 'server'];

export interface ModsToolbarProps {
  filters: ModsFilters;
  onChange: (filters: ModsFilters) => void;
  items: readonly InventoryItem[];
  updatableCount: number;
  /** Mods removidos, arquivados ou parados (W-04). */
  unmaintainedCount: number;
  onView: (view: ModsView) => void;
}

export function ModsToolbar({
  filters,
  onChange,
  items,
  updatableCount,
  unmaintainedCount,
  onView,
}: ModsToolbarProps) {
  const { t } = useTranslation('editor');
  const { t: tUpdates } = useTranslation('atualizacoes');
  const { t: tMaintenance } = useTranslation('manutencao');
  const problems = items.filter((item) => item.state !== 'ok').length;
  const pinned = items.filter((item) => item.pinned).length;
  const optional = items.filter((item) => item.optional).length;
  return (
    <div className="toolbar modbar" role="search" aria-label={t('mods.filtros.rotulo')}>
      <div className="inputwrap">
        <Icon icon={Search} />
        <input
          className="input"
          type="search"
          value={filters.search}
          placeholder={t('mods.filtros.buscar')}
          aria-label={t('mods.filtros.buscar')}
          onChange={(event) => {
            onChange({ ...filters, search: event.target.value });
          }}
        />
      </div>
      <div className="modbar__group" role="group" aria-label={t('mods.filtros.grupo')}>
        <FilterSelect
          label={t('mods.filtros.tipo')}
          value={filters.kind}
          onChange={(kind) => {
            onChange({ ...filters, kind });
          }}
          options={[
            [null, t('mods.filtros.tipoTodos')],
            ...KINDS.map((kind) => [kind, t(`mods.grupos.${kind}`)] as const),
          ]}
        />
        <FilterSelect
          label={t('mods.filtros.fonte')}
          value={filters.source}
          onChange={(source) => {
            onChange({ ...filters, source });
          }}
          options={[
            [null, t('mods.filtros.fonteTodas')],
            ...SOURCES.map((source) => [source, t(`mods.fonte.${source}`)] as const),
          ]}
        />
        <FilterSelect
          label={t('mods.filtros.lado')}
          value={filters.side}
          onChange={(side) => {
            onChange({ ...filters, side });
          }}
          options={[
            [null, t('mods.filtros.ladoTodos')],
            ...SIDES.map((side) => [side, t(`mods.lado.${side}`)] as const),
          ]}
        />
        <FilterSelect
          label={t('mods.filtros.mostrar')}
          value={filters.show}
          onChange={(show) => {
            onChange({ ...filters, show });
          }}
          options={[
            ['all', t('mods.filtros.mostrarTudo')],
            ['problems', t('mods.filtros.mostrarProblemas', { count: problems })],
            ['updates', tUpdates('filtro', { count: updatableCount })],
            ['pinned', t('mods.filtros.mostrarFixados', { count: pinned })],
            ['optional', t('mods.filtros.mostrarOpcionais', { count: optional })],
            ['maintenance', tMaintenance('filtro', { count: unmaintainedCount })],
          ]}
        />
        {hasFilters(filters) ? (
          <Button
            variant="ghost"
            size="sm"
            icon={X}
            className="modbar__clear"
            title={t('mods.filtros.limpar')}
            onClick={() => {
              onChange(NO_FILTERS);
            }}
          >
            {t('mods.filtros.limpar')}
          </Button>
        ) : null}
        <ViewAs view="lista" onChange={onView} />
      </div>
    </div>
  );
}

/** Um filtro da barra. A caixa pode cortar o valor escolhido: a dica mostra ele inteiro. */
function FilterSelect<Value extends string | null>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: Value;
  /** Valor e texto de cada opção; `null` é "todos". */
  options: readonly (readonly [Value, string])[];
  onChange: (value: Value) => void;
}) {
  return (
    <select
      className="select"
      aria-label={label}
      title={options.find(([option]) => option === value)?.[1]}
      value={value ?? ''}
      onChange={(event) => {
        const chosen = options.find(([option]) => (option ?? '') === event.target.value);
        if (chosen) onChange(chosen[0]);
      }}
    >
      {options.map(([option, text]) => (
        <option key={option ?? ''} value={option ?? ''}>
          {text}
        </option>
      ))}
    </select>
  );
}
