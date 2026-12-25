/**
 * O layout da tela do Sensor Sculk (ADR-0180; HANDOFF §5 e §7), dentro de um pack e em "Analisar um
 * log": o cabeçalho com **Nova conversa**, o menu do pack aberto, para onde vai o foco ao trocar de
 * conversa e os textos cortados com a dica. O que a conversa faz está em `Ai.test.tsx`.
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type { SecretsStatus } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { mockBackend } from '../../../test/backend';
import { renderApp } from '../../../test/render';
import { editorBackend } from '../../pack-editor/testing';
import { fakeAiHandlers } from '../../settings/ai/testing';
import { CONVERSATION_ID, makeSources, makeSummary, makeView } from './ai.fixtures';

const KEYS: SecretsStatus = {
  curseforge: false,
  gemini: true,
  openai: false,
  anthropic: false,
  github: false,
};

const LONG_TITLE =
  'O mixin do Rails chama um método que o Create 6 tirou, e por isso o jogo fecha ao entrar no mundo.';

function setupPack() {
  const summary = makeSummary({ title: LONG_TITLE });
  return editorBackend({
    handlers: {
      ...fakeAiHandlers(() => KEYS, { provider: 'gemini' }).handlers,
      secrets_status: () => KEYS,
      ai_sources_list: () => makeSources(),
      ai_conversations_list: () => [summary],
      ai_conversation_get: () => makeView({ summary }),
    },
  });
}

/** O cabeçalho da tela: o título dela e as ações ao lado. */
async function findHeader(title: string): Promise<HTMLElement> {
  const heading = await screen.findByRole(
    'heading',
    { level: 1, name: title },
    { timeout: 10_000 },
  );
  const header = heading.closest<HTMLElement>('.pagehead');
  if (!header) throw new Error('o título não está num cabeçalho de tela');
  return header;
}

describe('Sensor Sculk: layout da tela (ADR-0180)', () => {
  it('o cabeçalho diz o que a tela faz e leva Nova conversa, que saiu da lista; axe', async () => {
    const { url } = setupPack();
    renderApp(`${url}/ia/${CONVERSATION_ID}`);
    const header = await findHeader('Sensor Sculk');
    expect(
      within(header).getByText('Conversar com o Sculk sobre um problema do pack'),
    ).toBeDefined();
    await screen.findByRole('heading', { level: 2, name: LONG_TITLE });
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    expect(within(list).queryByRole('button', { name: 'Nova conversa' })).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();

    await userEvent.setup().click(within(header).getByRole('button', { name: 'Nova conversa' }));
    const title = await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });
    // O leitor de tela ouve o que mudou (a conversa), e não o título da seção, que é o mesmo.
    await waitFor(() => {
      expect(document.activeElement).toBe(title);
    });
  });

  it('o menu do pack fica inteiro, como nas outras seções', async () => {
    const { url } = setupPack();
    renderApp(`${url}/ia`);
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' }, { timeout: 10_000 });
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    expect(menu.className).not.toContain('secmenu--compact');
    expect(within(menu).getByText('Sensor Sculk')).toBeDefined();
  });

  it('o título e a origem que a lista corta aparecem inteiros na dica', async () => {
    const { url } = setupPack();
    renderApp(`${url}/ia`);
    const list = await screen.findByRole(
      'complementary',
      { name: 'Conversas' },
      { timeout: 10_000 },
    );
    expect((await within(list).findByText(LONG_TITLE)).title).toBe(LONG_TITLE);
    expect(within(list).getByText('Travamento de 03/10 às 21:10').title).toBe(
      'Travamento de 03/10 às 21:10',
    );
  });

  it('Analisar um log tem o mesmo cabeçalho, com Nova conversa fora da lista; axe', async () => {
    const summary = makeSummary({ title: LONG_TITLE });
    mockBackend({
      secrets_status: () => KEYS,
      ai_settings_get: () => ({
        provider: 'gemini',
        keyConfigured: true,
        models: null,
        providers: [],
      }),
      ai_models_get: () => ({ economical: 'gemini-9.1-flash', careful: 'gemini-9.1-flash' }),
      ai_standalone_list: () => [summary],
      ai_standalone_get: () => makeView({ summary }),
    });
    renderApp(`/analisar-log/${CONVERSATION_ID}`);
    const header = await findHeader('Analisar um log');
    expect(within(header).getByText(/sem precisar de um pack/)).toBeDefined();
    await screen.findByRole('heading', { level: 2, name: LONG_TITLE });
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    expect(within(list).queryByRole('button', { name: 'Nova conversa' })).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();
    await userEvent.setup().click(within(header).getByRole('button', { name: 'Nova conversa' }));
    expect(await screen.findByRole('heading', { level: 2, name: 'Nova análise' })).toBeDefined();
  });
});
