/**
 * Ordem de leitura da tela do teste durante a preparação (SPEC T13): o painel "Etapas do teste"
 * com a lista de etapas, o progresso (ou os downloads manuais) e "Este teste". Com o jogo aberto,
 * as etapas voltam a ser só a faixa, sem título. O jsdom não mede layout: a altura do console é
 * medida em `e2e/player-test.e2e.ts`.
 */
import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';

import type { GameState, PackId } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import type { Handler } from '../../../test/backend';
import { renderApp } from '../../../test/render';
import { editorBackend } from '../../pack-editor/testing';
import { useTestStore } from '../store';
import { makeGame } from '../test.fixtures';

afterEach(() => {
  useTestStore.setState({ game: null, runs: {}, packChanged: {} });
});

/** Abre a tela do teste, pelo botão do cabeçalho, com o jogo do pack em `state`. */
async function openTest(
  state: GameState['state'],
  button: string,
  handlers: Record<string, Handler> = {},
) {
  let packId = '' as PackId;
  const setup = editorBackend({
    handlers: { test_game_state: () => makeGame(packId, state), ...handlers },
  });
  packId = setup.row.id;
  renderApp(setup.url);
  await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
  const header = screen.getByRole('banner', { name: 'Pack aberto' });
  await userEvent.setup().click(await within(header).findByRole('button', { name: button }));
}

/** Se `first` vem antes de `second` na ordem de leitura. */
function comesBefore(first: Element, second: Element): boolean {
  return Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING);
}

describe('etapas durante a preparação', () => {
  it('título visível e a lista no painel dele, antes do progresso e de "Este teste"; axe', async () => {
    await openTest('preparing', 'Testando… ver progresso');
    const title = await screen.findByRole('heading', { level: 2, name: 'Etapas do teste' });
    const steps = screen.getByRole('list', { name: 'Etapas do teste' });
    expect(title.closest('.panel')?.contains(steps)).toBe(true);
    expect(within(steps).getAllByRole('listitem')).toHaveLength(5);
    expect(steps.querySelectorAll('[aria-current="step"]')).toHaveLength(1);

    const progress = screen.getByRole('progressbar');
    const thisTest = screen.getByRole('complementary', { name: 'Este teste' });
    expect(comesBefore(title, steps)).toBe(true);
    expect(comesBefore(steps, progress)).toBe(true);
    expect(comesBefore(progress, thisTest)).toBe(true);
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('esperando download manual: as etapas ficam antes da lista de mods, com "Este teste" depois', async () => {
    await openTest('preparing', 'Testando… ver progresso', {
      cf_blocked_list: () => [
        {
          metafile: 'mods/epicfight.pw.toml',
          name: 'Epic Fight',
          fileName: 'epicfight-forge-20.9.4-1.20.1.jar',
          hasPage: true,
          status: { state: 'waiting' },
        },
      ],
    });
    const table = await screen.findByRole('table', { name: 'Mods para baixar à mão' });
    expect(screen.getByRole('heading', { level: 2, name: 'Etapas do teste' })).toBeDefined();
    expect(comesBefore(screen.getByRole('list', { name: 'Etapas do teste' }), table)).toBe(true);
    expect(comesBefore(table, screen.getByRole('complementary', { name: 'Este teste' }))).toBe(
      true,
    );
  });

  it('jogo aberto: a faixa de etapas continua, sem título', async () => {
    await openTest('running', 'Jogo aberto: ver teste', { test_live_console: () => [] });
    await screen.findByRole('heading', { level: 1, name: 'Jogo aberto' });
    expect(screen.getByRole('list', { name: 'Etapas do teste' })).toBeDefined();
    expect(screen.queryByRole('heading', { name: 'Etapas do teste' })).toBeNull();
  });
});
