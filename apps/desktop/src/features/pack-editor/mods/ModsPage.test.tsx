/**
 * Lista de Mods (SPEC T06; CA-T06-05): o que é redesenhado a cada clique e as linhas dos grupos
 * virtualizados quando algo acima deles muda de altura. No app inteiro, com o backend simulado.
 */
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { MAIN_ID } from '../../../app/layout/focus';
import type * as PixelArt from '../../../components/common/PixelArt';
import { renderApp } from '../../../test/render';
import { makeInventory, makeItem } from '../editor.fixtures';
import { editorBackend } from '../testing';
import { ROW_HEIGHT } from './ItemGroupTable';

/** Os itens cuja linha foi desenhada, na ordem: cada linha desenha o seu ícone uma vez. */
const drawn = vi.hoisted((): string[] => []);
vi.mock('../../../components/common/PixelArt', async (original) => ({
  ...(await original<typeof PixelArt>()),
  NameTile: ({ seed }: { seed: string }) => {
    drawn.push(seed);
    return null;
  },
}));

afterEach(() => {
  vi.restoreAllMocks();
});

const names = (prefix: string, count: number) =>
  Array.from({ length: count }, (_, index) => `${prefix} ${String(index).padStart(3, '0')}`);

async function openMods(url: string) {
  renderApp(url);
  await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
}

describe('lista de Mods', () => {
  it('ui-pack-editor-5: marcar uma caixa redesenha só a linha dela', async () => {
    const { url } = editorBackend({
      inventory: makeInventory(names('Mod', 20).map((name) => makeItem({ name }))),
    });
    await openMods(url);
    const user = userEvent.setup();
    const box = screen.getByRole<HTMLInputElement>('checkbox', { name: 'Selecionar Mod 007' });
    drawn.length = 0;
    await user.click(box);
    await waitFor(() => {
      expect(box.checked).toBe(true);
    });
    expect(drawn).toEqual(['Mod 007']);
  });

  it('ui-pack-editor-2: recolher e abrir Mods não deixa o grupo de baixo em branco', async () => {
    const packs = names('Pacote', 150).map((name) =>
      makeItem({
        name,
        kind: 'resourcePack',
        path: `resourcepacks/${name.toLowerCase().replace(' ', '-')}.pw.toml`,
      }),
    );
    const { url } = editorBackend({
      inventory: makeInventory([...names('Mod', 300).map((name) => makeItem({ name })), ...packs]),
    });
    // O jsdom não mede: a área que rola tem 900 px, e os resource packs começam abaixo das 300
    // linhas de Mods ou, com Mods recolhido, no alto da tela.
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.id === MAIN_ID ? 900 : 0;
    });
    const table = (group: string) =>
      screen.queryByRole('table', { name: `Itens do pack: ${group}` });
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
      this: HTMLElement,
    ) {
      const below = this.tagName === 'TBODY' && this.parentElement === table('Resource packs');
      const y = !below ? 0 : table('Mods') ? 300 * ROW_HEIGHT : 300;
      return { top: y, bottom: y, left: 0, right: 0, width: 0, height: 0, x: 0, y } as DOMRect;
    });
    const screenRows = Math.ceil(900 / ROW_HEIGHT);
    const rows = () => table('Resource packs')?.querySelectorAll('tr.modrow').length ?? 0;

    await openMods(url);
    expect(rows()).toBeLessThan(screenRows);
    const user = userEvent.setup();
    const toggle = screen.getByRole('button', { name: 'Mods', expanded: true });
    await user.click(toggle);
    expect(rows()).toBeGreaterThan(screenRows);
    await user.click(toggle);
    expect(rows()).toBeLessThan(screenRows);
  });
});
