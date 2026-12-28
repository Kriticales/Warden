/**
 * O layout da tela do Sensor Sculk (ADR-0180; HANDOFF §5 e §7), dentro de um pack e em "Analisar um
 * log": o cabeçalho com **Nova conversa**, o menu do pack aberto, para onde vai o foco ao trocar de
 * conversa e os textos cortados com a dica. O que a conversa faz está em `Ai.test.tsx`.
 */
import { createMemoryHistory } from '@tanstack/react-router';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { App, createQueryClient } from '../../../app/App';

import type { AiConversationView, SecretsStatus } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { deferred, mockBackend, type Handler } from '../../../test/backend';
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

function setupPack(handlers: Record<string, Handler> = {}) {
  const summary = makeSummary({ title: LONG_TITLE });
  return editorBackend({
    handlers: {
      ...fakeAiHandlers(() => KEYS, { provider: 'gemini' }).handlers,
      secrets_status: () => KEYS,
      ai_sources_list: () => makeSources(),
      ai_conversations_list: () => [summary],
      ai_conversation_get: () => makeView({ summary }),
      ...handlers,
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
    // O título aparece já durante a leitura: o axe só vale com a conversa lida.
    await screen.findByRole('button', { name: /^Detalhes/ }, { timeout: 10_000 });
    expect(screen.getByRole('heading', { level: 2, name: LONG_TITLE })).toBeDefined();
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
    expect(within(menu).getByText('Sensor Sculk')).toBeDefined();
  });

  it('ao abrir uma conversa ainda não lida, o título já recebe o foco durante a espera', async () => {
    const loading = deferred<AiConversationView>();
    const { url } = setupPack({ ai_conversation_get: () => loading.promise });
    const user = userEvent.setup();
    renderApp(`${url}/ia`);
    const list = await screen.findByRole('complementary', { name: 'Conversas' });
    await user.click(await within(list).findByRole('link', { name: /^O mixin do Rails/ }));
    await screen.findByText('Lendo a conversa…');
    const title = screen.getByRole('heading', { level: 2, name: LONG_TITLE });
    await waitFor(() => {
      expect(document.activeElement).toBe(title);
    });

    const updatedTitle = 'O travamento veio do Rails.';
    loading.resolve(makeView({ summary: makeSummary({ title: updatedTitle }) }));
    expect(await screen.findByRole('heading', { level: 2, name: updatedTitle })).toBe(title);
    expect(document.activeElement).toBe(title);
  });

  it('sem o título na lista, o foco passa do título da tela para o da conversa quando ela chega', async () => {
    const loading = deferred<AiConversationView>();
    const { url } = setupPack({
      ai_conversations_list: () => deferred<never>().promise,
      ai_conversation_get: () => loading.promise,
    });
    const history = createMemoryHistory({ initialEntries: [`${url}/ia`] });
    render(<App history={history} queryClient={createQueryClient()} />);
    const header = await findHeader('Sensor Sculk');
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });

    act(() => {
      history.push(`${url}/ia/${CONVERSATION_ID}`);
    });
    await screen.findByText('Lendo a conversa…');
    const screenTitle = within(header).getByRole('heading', { level: 1 });
    await waitFor(() => {
      expect(document.activeElement).toBe(screenTitle);
    });

    loading.resolve(makeView({ summary: makeSummary({ title: LONG_TITLE }) }));
    const title = await screen.findByRole('heading', { level: 2, name: LONG_TITLE });
    await waitFor(() => {
      expect(document.activeElement).toBe(title);
    });
  });

  it('o título que chega depois não puxa o foco de quem já foi para outro lugar', async () => {
    const loading = deferred<AiConversationView>();
    const { url } = setupPack({
      ai_conversations_list: () => deferred<never>().promise,
      ai_conversation_get: () => loading.promise,
    });
    const history = createMemoryHistory({ initialEntries: [`${url}/ia`] });
    render(<App history={history} queryClient={createQueryClient()} />);
    const header = await findHeader('Sensor Sculk');
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });

    act(() => {
      history.push(`${url}/ia/${CONVERSATION_ID}`);
    });
    await screen.findByText('Lendo a conversa…');
    const screenTitle = within(header).getByRole('heading', { level: 1 });
    await waitFor(() => {
      expect(document.activeElement).toBe(screenTitle);
    });
    const other = within(header).getByRole('button', { name: 'Nova conversa' });
    act(() => {
      other.focus();
    });

    loading.resolve(makeView({ summary: makeSummary({ title: LONG_TITLE }) }));
    await screen.findByRole('button', { name: /^Detalhes/ });
    expect(document.activeElement).toBe(other);
  });

  it('pelo menu do pack, a Nova conversa também fecha Detalhes', async () => {
    const { url } = setupPack();
    const user = userEvent.setup();
    renderApp(`${url}/ia/${CONVERSATION_ID}`);
    await user.click(await screen.findByRole('button', { name: /^Detalhes/ }, { timeout: 10_000 }));
    expect(screen.getByRole('complementary', { name: 'Detalhes' })).toBeDefined();

    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    await user.click(within(menu).getByRole('link', { name: /Sensor Sculk/ }));
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    await user.click(within(list).getByRole('link', { name: /^O mixin do Rails/ }));
    await screen.findByRole('button', { name: /^Detalhes/ });
    expect(screen.queryByRole('complementary', { name: 'Detalhes' })).toBeNull();
  });

  it('voltando pelo histórico para a Nova conversa, Detalhes não reabre sozinha', async () => {
    const { url } = setupPack();
    const user = userEvent.setup();
    const history = createMemoryHistory({ initialEntries: [`${url}/ia`] });
    render(<App history={history} queryClient={createQueryClient()} />);
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' }, { timeout: 10_000 });
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    await user.click(await within(list).findByRole('link', { name: /^O mixin do Rails/ }));
    await user.click(await screen.findByRole('button', { name: /^Detalhes/ }));
    expect(screen.getByRole('complementary', { name: 'Detalhes' })).toBeDefined();

    act(() => {
      history.back();
    });
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });
    await user.click(within(list).getByRole('link', { name: /^O mixin do Rails/ }));
    await screen.findByRole('button', { name: /^Detalhes/ });
    expect(screen.queryByRole('complementary', { name: 'Detalhes' })).toBeNull();
  });

  it('Nova conversa fecha Detalhes antes de voltar a uma conversa da lista', async () => {
    const { url } = setupPack();
    const user = userEvent.setup();
    renderApp(`${url}/ia/${CONVERSATION_ID}`);
    const header = await findHeader('Sensor Sculk');
    await user.click(await screen.findByRole('button', { name: /^Detalhes/ }));
    expect(screen.getByRole('complementary', { name: 'Detalhes' })).toBeDefined();

    await user.click(within(header).getByRole('button', { name: 'Nova conversa' }));
    await screen.findByRole('heading', { level: 2, name: 'Nova conversa' });
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    await user.click(within(list).getByRole('link', { name: /^O mixin do Rails/ }));
    await screen.findByRole('button', { name: /^Detalhes/ });
    expect(screen.queryByRole('complementary', { name: 'Detalhes' })).toBeNull();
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
    // O título aparece já durante a leitura: o axe só vale com a conversa lida.
    await screen.findByRole('button', { name: /^Detalhes/ }, { timeout: 10_000 });
    expect(screen.getByRole('heading', { level: 2, name: LONG_TITLE })).toBeDefined();
    const list = screen.getByRole('complementary', { name: 'Conversas' });
    expect(within(list).queryByRole('button', { name: 'Nova conversa' })).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();
    await userEvent.setup().click(within(header).getByRole('button', { name: 'Nova conversa' }));
    expect(await screen.findByRole('heading', { level: 2, name: 'Nova análise' })).toBeDefined();
  });
});
