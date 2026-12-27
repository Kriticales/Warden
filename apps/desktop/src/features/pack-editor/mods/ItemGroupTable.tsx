/**
 * Um grupo da lista de Mods (por tipo ou pelos grupos do usuário): título recolhível com a
 * contagem e a tabela. Sem título ("Agrupar por: nenhum"), é a lista inteira numa tabela só (`design/system/components.js` → `group` de `screens-pack.js`).
 *
 * Virtualizada (SPEC T06: fluida com 500 itens): acima de `VIRTUALIZE_FROM` linhas, só as que
 * estão na tela (mais uma folga) existem no DOM; espaçadores no começo e no fim mantêm a altura
 * e a barra de rolagem. A rolagem é a do `<main>` do pack, a mesma das outras seções.
 */
import { useVirtualizer } from '@tanstack/react-virtual';
import { ArrowUpDown, ChevronDown } from 'lucide-react';
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../../components/ui/icon';
import { Tooltip } from '../../../components/ui/tooltip';
import type { InventoryItem } from '../../../lib/ipc/bindings';

/**
 * A partir de quantas linhas o grupo é virtualizado: cerca de duas telas. Um grupo de 50 shaders
 * inteiro no DOM pesava em cada quadro da rolagem, mesmo fora da tela (`docs/DESEMPENHO.md`).
 */
export const VIRTUALIZE_FROM = 40;
/**
 * Altura de uma linha comum: a de `.modtable .modrow td` (`editor.css`). O conteúdo (nome e
 * descrição) cabe nela; com o selo de atualização a linha passa 1 px, e com **Atualizar**, 11 px.
 */
export const ROW_HEIGHT = 48;
/**
 * Altura do título da tabela, arredondada para baixo (32 px de texto e margens, mais a borda): só
 * entra na altura mínima do grupo, que não pode passar da real.
 */
const HEAD_HEIGHT = 32;
/** Linhas a mais renderizadas acima e abaixo da área visível. */
const OVERSCAN = 12;

export interface ItemGroupTableProps {
  /** Identifica o grupo nos `id`s. */
  groupKey: string;
  /** Nome do grupo, ou `null` para a lista sem agrupamento. */
  title: string | null;
  items: readonly InventoryItem[];
  /**
   * O que muda a altura do conteúdo acima do grupo sem mudar `items` (grupos recolhidos, barra de
   * seleção, avisos). Quando ela muda, o grupo virtualizado mede de novo onde está.
   */
  layoutKey: string;
  collapsed: boolean;
  onToggleCollapsed: () => void;
  /** Todos os itens do grupo estão selecionados? (`'some'`: só alguns). */
  allSelected: boolean | 'some';
  onSelectAll: (selected: boolean) => void;
  sortDirection: 'asc' | 'desc';
  onSort: () => void;
  renderRow: (item: InventoryItem, rowIndex: number | undefined) => ReactNode;
}

export function ItemGroupTable({
  groupKey,
  title,
  items,
  layoutKey,
  collapsed,
  onToggleCollapsed,
  allSelected,
  onSelectAll,
  sortDirection,
  onSort,
  renderRow,
}: ItemGroupTableProps) {
  const { t } = useTranslation('editor');
  const name = title ?? t('mods.titulo');
  const headId = `grupo-${groupKey}`;
  const bodyId = `grupo-${groupKey}-itens`;
  const virtual = items.length >= VIRTUALIZE_FROM;
  return (
    <section
      className="listgroup"
      aria-labelledby={title === null ? undefined : headId}
      aria-label={title === null ? name : undefined}
    >
      {title === null ? null : (
        <div className="listgroup__head">
          <button
            type="button"
            className="listgroup__toggle"
            id={headId}
            aria-expanded={!collapsed}
            aria-controls={bodyId}
            onClick={onToggleCollapsed}
          >
            <Icon icon={ChevronDown} />
            {title}
          </button>
          <span className="count">{items.length}</span>
        </div>
      )}
      <div id={bodyId} hidden={collapsed}>
        {collapsed ? null : (
          // A altura mínima segura a barra de rolagem na troca das linhas: `.modlist` é um
          // contêiner (`@container mods`), e o WebKit mede a página no meio da troca, já sem as
          // linhas velhas e ainda sem as novas. A lista encolhia nesse instante, e quem rolava
          // para longe era jogado de volta para o meio dela.
          <div
            className="tablewrap"
            style={virtual ? { minHeight: items.length * ROW_HEIGHT + HEAD_HEIGHT } : undefined}
          >
            <table
              className="table modtable"
              aria-label={t('mods.tabela.legenda', { grupo: name })}
              aria-rowcount={items.length + 1}
            >
              <thead>
                <tr aria-rowindex={1}>
                  <th className="modrow__check">
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={allSelected === true}
                        ref={(input) => {
                          if (input) input.indeterminate = allSelected === 'some';
                        }}
                        aria-label={t('mods.tabela.selecionarTodos', { grupo: name })}
                        onChange={(event) => {
                          onSelectAll(event.target.checked);
                        }}
                      />
                    </label>
                  </th>
                  <th aria-sort={sortDirection === 'asc' ? 'ascending' : 'descending'}>
                    <button
                      type="button"
                      className="sort"
                      aria-label={t('mods.tabela.ordenarNome')}
                      onClick={onSort}
                    >
                      {t('mods.tabela.nome')} <Icon icon={ArrowUpDown} size="sm" />
                    </button>
                  </th>
                  <th className="modtable__ver">{t('mods.tabela.versao')}</th>
                  <th className="modtable__source">{t('mods.tabela.fonte')}</th>
                  <th className="modtable__side">
                    <Tooltip content={t('mods.tabela.ladoDica')}>
                      <button type="button" className="modlist__hint">
                        {t('mods.tabela.lado')}
                      </button>
                    </Tooltip>
                  </th>
                </tr>
              </thead>
              {virtual ? (
                <VirtualBody items={items} layoutKey={layoutKey} renderRow={renderRow} />
              ) : (
                <tbody>{items.map((item) => renderRow(item, undefined))}</tbody>
              )}
            </table>
          </div>
        )}
      </div>
    </section>
  );
}

function VirtualBody({
  items,
  layoutKey,
  renderRow,
}: {
  items: readonly InventoryItem[];
  layoutKey: string;
  renderRow: ItemGroupTableProps['renderRow'];
}) {
  const body = useRef<HTMLTableSectionElement>(null);
  // `null` até a primeira medida (antes da pintura): sem ela, um grupo abaixo da tela se
  // acharia no topo e montaria uma tela de linhas à toa ao abrir o pack (A-04).
  const [margin, setMargin] = useState<number | null>(null);
  // O `<main>` em volta da lista, não o de id `conteudo`: com o pack indisponível, esse é o do
  // aviso, e a moldura do pack continua montada e escondida (`PackLayout`).
  const scroller = () => body.current?.closest('main') ?? null;

  // O TanStack Virtual devolve funções que o React Compiler não memoiza; este componente fica
  // fora da compilação, o que é o esperado para a lista virtualizada.
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: scroller,
    estimateSize: () => ROW_HEIGHT,
    overscan: OVERSCAN,
    scrollMargin: margin ?? 0,
    getItemKey: (index) => items[index]?.path ?? index,
    // Sem medidas (testes, primeira pintura): uma tela de 900 px.
    initialRect: { width: 1200, height: 900 },
  });
  const height = virtualizer.scrollRect?.height;

  // Distância do começo das linhas até o topo do conteúdo rolável (muda com avisos, filtros e
  // grupos acima deste). A altura entra porque uma lista montada escondida não tem medidas: ela
  // mede de novo quando aparece. Sem a lista de dependências, cada linha rolada leria o layout.
  useLayoutEffect(() => {
    const main = scroller();
    if (!body.current || !main) return;
    const top =
      body.current.getBoundingClientRect().top - main.getBoundingClientRect().top + main.scrollTop;
    if (margin === null || Math.abs(top - margin) > 1) setMargin(top);
  }, [items, layoutKey, margin, height]);

  const rows = margin === null ? [] : virtualizer.getVirtualItems();
  const first = rows[0];
  const last = rows[rows.length - 1];
  const start = margin ?? 0;
  const before = first ? first.start - start : 0;
  const after = last ? virtualizer.getTotalSize() - (last.end - start) : virtualizer.getTotalSize();
  return (
    <tbody ref={body}>
      {before > 0 ? (
        <tr aria-hidden="true" className="modlist__spacer" style={{ height: before }} />
      ) : null}
      {rows.map((row) => {
        const item = items[row.index];
        return item ? renderRow(item, row.index + 2) : null;
      })}
      {after > 0 ? (
        <tr aria-hidden="true" className="modlist__spacer" style={{ height: after }} />
      ) : null}
    </tbody>
  );
}
