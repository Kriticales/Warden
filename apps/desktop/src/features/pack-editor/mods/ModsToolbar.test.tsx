/**
 * Barra de busca e filtros de Mods e o que a tabela corta (SPEC T06; ADR-0200): "Ver como" é o
 * último controle, no mesmo lugar em Lista e em Grafo, e todo texto cortado fica inteiro na dica.
 */
import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { axeComponent } from '../../../test/axe';
import { renderApp } from '../../../test/render';
import { makeInventory, makeItem } from '../editor.fixtures';
import { editorBackend } from '../testing';

const LONG = {
  name: 'Um mod de nome comprido que não cabe na coluna do nome em 1024 px',
  version: 'um-arquivo-de-nome-comprido-1.21.1-NeoForge-12.4.567.jar',
  summary: 'Uma descrição comprida que a linha da lista corta com reticências antes do fim',
};

async function openMods() {
  const { url } = editorBackend({ inventory: makeInventory([makeItem(LONG)]) });
  renderApp(url);
  await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
}

/** Os controles da barra, na ordem do Tab e do leitor de tela. */
function controls(bar: HTMLElement): string[] {
  const found = bar.querySelectorAll('input, select, [role="radiogroup"], button:not([role])');
  return Array.from(found, (control) => {
    const labelledBy = control.getAttribute('aria-labelledby');
    return (
      control.getAttribute('aria-label') ??
      (labelledBy ? document.getElementById(labelledBy)?.textContent : control.textContent) ??
      ''
    );
  });
}

describe('barra de filtros de Mods', () => {
  it('tela-5: os filtros e o Ver como formam um grupo só, com Ver como no fim', async () => {
    await openMods();
    const bar = screen.getByRole('search', { name: 'Busca e filtros' });
    const group = within(bar).getByRole('group', { name: 'Filtros e exibição' });
    expect(controls(bar)).toEqual([
      'Buscar no pack',
      'Agrupar por',
      'Grupo',
      'Tipo',
      'Fonte',
      'Lado',
      'Mostrar',
      'Ver como',
    ]);
    expect(controls(group)).toEqual([
      'Agrupar por',
      'Grupo',
      'Tipo',
      'Fonte',
      'Lado',
      'Mostrar',
      'Ver como',
    ]);

    // Com um filtro ligado, Limpar filtros entra antes do Ver como, que não sai do fim.
    const user = userEvent.setup();
    await user.selectOptions(within(group).getByRole('combobox', { name: 'Lado' }), 'both');
    expect(controls(group).slice(-2)).toEqual(['Limpar filtros', 'Ver como']);
    expect(await axeComponent(bar)).toHaveNoViolations();
    await user.click(within(group).getByRole('button', { name: 'Limpar filtros' }));
    expect(within(group).getByRole<HTMLSelectElement>('combobox', { name: 'Lado' }).value).toBe('');
  });

  it('tela-5: no Grafo, Ver como fica no mesmo lugar, no fim da barra', async () => {
    await openMods();
    await userEvent.setup().click(screen.getByRole('radio', { name: 'Grafo' }));
    await screen.findByRole('combobox', { name: 'Profundidade' });
    const bar = screen.getByRole('radiogroup', { name: 'Ver como' }).closest('.toolbar');
    expect(bar).toBeInstanceOf(HTMLElement);
    expect(controls(bar as HTMLElement).slice(-2)).toEqual(['Profundidade', 'Ver como']);
  });

  it('tela-5: nome, descrição, versão e filtro cortados ficam inteiros na dica', async () => {
    await openMods();
    for (const text of [LONG.name, LONG.summary, LONG.version]) {
      expect(screen.getByTitle(text).textContent).toBe(text);
    }
    const side = screen.getByRole('combobox', { name: 'Lado' });
    await userEvent.setup().selectOptions(side, 'both');
    expect(side.title).toBe('Cliente e servidor');
  });
});
