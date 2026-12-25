/**
 * Menu lateral do pack (SPEC T05; ADR-0160): cada item é ícone, nome e contador. A descrição sai
 * da tela e continua na dica e para o leitor de tela.
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { axePage } from '../../../test/axe';
import { renderApp } from '../../../test/render';
import { editorBackend } from '../testing';

const DESCRIPTIONS = [
  'Mods, resource packs e shaders',
  'Arquivos de ajuste e scripts do pack',
  'Saúde do pack, problemas e travamentos',
  'Conversar com o Sculk sobre um problema do pack',
  'Versões salvas e publicação',
  'Gerar o pack para quem vai jogar',
];

async function openMenu() {
  const { url } = editorBackend();
  renderApp(`${url}/mods`);
  return screen.findByRole('navigation', { name: 'Seções do pack' }, { timeout: 10_000 });
}

describe('menu lateral do pack aberto', () => {
  it('mostra só o nome e o contador; a descrição é a descrição acessível do link', async () => {
    const menu = await openMenu();
    const mods = await within(menu).findByRole('link', { name: /^Mods\s*4 itens$/ });
    expect(mods.textContent).toBe('Mods4');

    for (const description of DESCRIPTIONS) {
      const link = within(menu).getByRole('link', { description });
      expect(link.textContent).not.toContain(description);
    }
    // O texto que serve de descrição não aparece na tela nem é lido solto pelo leitor.
    for (const description of DESCRIPTIONS) {
      expect(within(menu).getByText(description).hidden).toBe(true);
    }
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('o foco do teclado abre a dica com a descrição, sem trocar a descrição acessível', async () => {
    const menu = await openMenu();
    const user = userEvent.setup();
    const configs = within(menu).getByRole('link', { name: 'Configs' });
    for (let step = 0; step < 30 && document.activeElement !== configs; step += 1) {
      await user.tab();
    }
    expect(document.activeElement).toBe(configs);
    await waitFor(() => {
      expect(screen.getByRole('tooltip').textContent).toBe('Arquivos de ajuste e scripts do pack');
    });
    expect(
      within(menu).getByRole('link', { description: 'Arquivos de ajuste e scripts do pack' }),
    ).toBe(configs);
  });
});
