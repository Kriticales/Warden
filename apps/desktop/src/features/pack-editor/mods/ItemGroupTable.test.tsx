/**
 * Grupo virtualizado da lista de Mods (SPEC T06; A-04): um grupo abaixo da tela não monta
 * linhas antes de saber onde está. Antes, a primeira renderização supunha o grupo no topo da
 * área que rola e montava uma tela inteira de linhas que sumiam logo em seguida, o que pesava
 * na abertura de um pack com 500 itens.
 *
 * O jsdom não mede elementos: a área que rola (`#conteudo`) ganha 900 px de altura e o corpo
 * da tabela, a posição dada a cada teste.
 */
import { act, screen } from '@testing-library/react';
import { useState, type ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { renderWithProviders } from '../../../test/render';
import type { InventoryItem } from '../../../lib/ipc/bindings';
import { MAIN_ID } from '../../../app/layout/focus';
import { makeItem } from '../editor.fixtures';
import { ItemGroupTable, ROW_HEIGHT } from './ItemGroupTable';

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** A área que rola tem 900 px e o corpo da tabela começa em `top` px. */
function measure(top: number) {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.id === MAIN_ID ? 900 : 0;
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
    this: HTMLElement,
  ) {
    const y = this.tagName === 'TBODY' ? top : 0;
    return { top: y, bottom: y, left: 0, right: 0, width: 0, height: 0, x: 0, y } as DOMRect;
  });
}

/** Nada a fazer: os testes só olham as linhas montadas. */
const ignore = vi.fn();

function renderGroup(items: InventoryItem[]) {
  let move: (layoutKey: string) => void = () => undefined;
  const renderRow = vi.fn((item: InventoryItem) => (
    <tr key={item.path} className="modrow">
      <td>{item.name}</td>
    </tr>
  ));
  function Group() {
    const [layoutKey, setLayoutKey] = useState('');
    move = setLayoutKey;
    return (
      <ItemGroupTable
        groupKey="resourcePack"
        title="Resource packs"
        items={items}
        layoutKey={layoutKey}
        collapsed={false}
        onToggleCollapsed={ignore}
        allSelected={false}
        onSelectAll={ignore}
        sortDirection="asc"
        onSort={ignore}
        renderRow={renderRow}
      />
    );
  }
  renderWithProviders(
    <main id={MAIN_ID}>
      <Group />
    </main>,
  );
  return {
    renderRow,
    /** O que fica acima do grupo mudou (com os mesmos itens). */
    moveTo: (top: number) => {
      vi.restoreAllMocks();
      measure(top);
      act(() => {
        move(`começa em ${String(top)}`);
      });
    },
  };
}

const ITEMS = Array.from({ length: 300 }, (_, index) =>
  makeItem({ name: `Item ${String(index).padStart(3, '0')}`, kind: 'resourcePack' }),
);

/** Linhas de uma tela de 900 px. */
const SCREEN_ROWS = Math.ceil(900 / ROW_HEIGHT);

describe('ItemGroupTable virtualizado', () => {
  it('um grupo bem abaixo da tela não monta uma tela de linhas antes de medir onde está', () => {
    measure(20_000);
    const { renderRow } = renderGroup(ITEMS);
    // Só as linhas de folga do fim da área visível, nunca uma tela inteira.
    expect(renderRow.mock.calls.length).toBeLessThan(SCREEN_ROWS);
    // A altura de todas as linhas fica nos espaçadores: a barra de rolagem continua certa.
    const spacers = Array.from(document.querySelectorAll<HTMLElement>('tr.modlist__spacer'));
    const rowsHeight = document.querySelectorAll('tbody tr.modrow').length * ROW_HEIGHT;
    const spacersHeight = spacers.reduce((sum, spacer) => sum + parseFloat(spacer.style.height), 0);
    expect(spacersHeight + rowsHeight).toBe(ITEMS.length * ROW_HEIGHT);
  });

  it('um grupo no topo monta as linhas da tela', () => {
    measure(0);
    renderGroup(ITEMS);
    expect(screen.getByRole('table').querySelectorAll('tbody tr.modrow').length).toBeGreaterThan(
      SCREEN_ROWS,
    );
    expect(screen.getByText('Item 000')).toBeDefined();
  });

  it('ui-pack-editor-2: mede de novo quando o que está acima muda, com os mesmos itens', () => {
    const rows = () => document.querySelectorAll('tbody tr.modrow').length;
    measure(20_000);
    const { moveTo } = renderGroup(ITEMS);
    expect(rows()).toBeLessThan(SCREEN_ROWS);
    // O grupo de cima foi recolhido: este subiu para a tela.
    moveTo(300);
    expect(rows()).toBeGreaterThan(SCREEN_ROWS);
    // E foi aberto de novo.
    moveTo(20_000);
    expect(rows()).toBeLessThan(SCREEN_ROWS);
  });

  it('f-abrir-pack-mods-7: 50 itens abaixo da tela também não entram inteiros no DOM', () => {
    measure(20_000);
    renderGroup(ITEMS.slice(0, 50));
    const rows = document.querySelectorAll('tbody tr.modrow').length;
    expect(rows).toBeGreaterThan(0);
    expect(rows).toBeLessThan(SCREEN_ROWS);
  });

  it('acab-30: grupo montado com a moldura do pack escondida mede de novo quando ela aparece', () => {
    // Escondido, nada tem medida; à vista, a área rola 900 px e o grupo começa em 20.000 px.
    const visible = (node: HTMLElement) => node.closest('[hidden]') === null;
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.tagName === 'MAIN' && visible(this) ? 900 : 0;
    });
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
      this: HTMLElement,
    ) {
      const y = this.tagName === 'TBODY' && visible(this) ? 20_000 : 0;
      return { top: y, bottom: y, left: 0, right: 0, width: 0, height: 0, x: 0, y } as DOMRect;
    });
    const resized = new Map<Element, () => void>();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        readonly #notify: () => void;
        constructor(callback: (entries: unknown[]) => void) {
          this.#notify = () => {
            callback([]);
          };
        }
        observe(element: Element) {
          resized.set(element, this.#notify);
        }
        unobserve(element: Element) {
          resized.delete(element);
        }
        disconnect() {
          resized.clear();
        }
      },
    );

    // Como a moldura do pack: o aviso tem o `<main>` com o id enquanto ela está escondida.
    let show: () => void = () => undefined;
    function Frame({ children }: { children: ReactNode }) {
      const [away, setAway] = useState(true);
      show = () => {
        setAway(false);
      };
      return (
        <>
          {away ? <main id={MAIN_ID} /> : null}
          <main data-testid="moldura" id={away ? undefined : MAIN_ID} hidden={away}>
            {children}
          </main>
        </>
      );
    }
    renderWithProviders(
      <Frame>
        <ItemGroupTable
          groupKey="resourcePack"
          title="Resource packs"
          items={ITEMS}
          layoutKey=""
          collapsed={false}
          onToggleCollapsed={ignore}
          allSelected={false}
          onSelectAll={ignore}
          sortDirection="asc"
          onSort={ignore}
          renderRow={(item) => (
            <tr key={item.path} className="modrow">
              <td>{item.name}</td>
            </tr>
          )}
        />
      </Frame>,
    );
    act(() => {
      show();
    });
    const frame = screen.getByTestId('moldura');
    // A lista acompanha a área que rola em volta dela, não o `<main>` do aviso, que já saiu.
    expect(resized.has(frame)).toBe(true);
    act(() => {
      resized.get(frame)?.();
    });
    const rows = document.querySelectorAll('tbody tr.modrow').length;
    expect(rows).toBeGreaterThan(0);
    expect(rows).toBeLessThan(SCREEN_ROWS);
  });

  it('pa-6: a área do grupo guarda a altura de todas as linhas enquanto elas são trocadas', () => {
    measure(0);
    renderGroup(ITEMS);
    const table = screen.getByRole('table');
    const area = table.parentElement;
    // No meio da troca o WebKit mede a lista sem as linhas velhas e sem as novas.
    table.querySelectorAll('tbody tr').forEach((row) => {
      row.remove();
    });
    const kept = parseFloat(area?.style.minHeight ?? '');
    expect(kept).toBeGreaterThanOrEqual(ITEMS.length * ROW_HEIGHT);
    // Só o título da tabela a mais: altura sobrando seria um vão embaixo do grupo.
    expect(kept).toBeLessThan((ITEMS.length + 1) * ROW_HEIGHT);
  });

  it('pa-6: um grupo pequeno, inteiro no DOM, fica com a altura do conteúdo', () => {
    measure(0);
    renderGroup(ITEMS.slice(0, 10));
    expect(screen.getByRole('table').parentElement?.style.minHeight).toBe('');
  });
});
