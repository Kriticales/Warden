/**
 * Informações do pack e Ajustes do teste neste computador (T11), abertos pelo cabeçalho.
 */
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';

import type { JavaChoice } from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { deferred, type Handler } from '../../test/backend';
import { renderApp } from '../../test/render';
import { DECISIONS, makeChoice, makeMeta, makeTestSettingsView } from './editor.fixtures';
import { makeProfilesView } from '../test/profiles/profiles.fixtures';
import { useTestStore } from '../test/store';
import { makeGame } from '../test/test.fixtures';
import { editorBackend } from './testing';

afterEach(() => {
  useTestStore.setState({ game: null, runs: {}, packChanged: {} });
});

async function openPack(url: string) {
  renderApp(url);
  await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
}

describe('Informações do pack (T11)', () => {
  it('CA-T11-01 (interface): muda o nome e grava nome, autor e descrição do pack.toml', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        pack_meta_get: () => makeMeta({ author: 'Kriticales', description: 'Pack calmo.' }),
        pack_update_meta: ({ update }) => makeMeta(update as Record<string, string>),
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Editar informações' }));
    const dialog = await screen.findByRole('dialog', { name: 'Informações do pack' });
    const name = await within(dialog).findByRole<HTMLInputElement>('textbox', { name: 'Nome' });
    expect(name.value).toBe('Vale Sereno');
    expect(within(dialog).getByRole<HTMLInputElement>('textbox', { name: 'Autor' }).value).toBe(
      'Kriticales',
    );
    expect(dialog.textContent).toContain('Minecraft 1.20.1 · Forge 47.3.0');
    expect(await axePage(document.body)).toHaveNoViolations();

    await user.clear(name);
    await user.type(name, '  Vale Novo ');
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_update_meta')).toHaveLength(1);
    });
    expect(backend.callsOf('pack_update_meta')[0]?.args).toMatchObject({
      update: { name: 'Vale Novo', author: 'Kriticales', description: 'Pack calmo.' },
    });
    expect(await screen.findByText('Informações do pack salvas.')).toBeDefined();
  });

  it('fecha ao salvar mesmo quando o pack-changed da gravação relê o pack.toml antes da resposta', async () => {
    let meta = makeMeta();
    const opened = editorBackend({
      handlers: {
        pack_meta_get: () => meta,
        // Como o Rust: grava, avisa `pack-changed` (Meta) e só então responde. A resposta espera
        // a releitura, para o formulário refazer (nome novo) antes de o comando terminar.
        pack_update_meta: async ({ update }) => {
          meta = makeMeta(update as Record<string, string>);
          const reads = opened.backend.callsOf('pack_meta_get').length;
          await opened.backend.emit('pack-changed', {
            packId: opened.row.id,
            areas: ['meta'],
            external: false,
          });
          await waitFor(() => {
            expect(opened.backend.callsOf('pack_meta_get').length).toBeGreaterThan(reads);
          });
          await new Promise((resolve) => setTimeout(resolve, 50));
          return meta;
        },
      },
    });
    await openPack(opened.url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Editar informações' }));
    const dialog = await screen.findByRole('dialog', { name: 'Informações do pack' });
    const name = await within(dialog).findByRole<HTMLInputElement>('textbox', { name: 'Nome' });
    await user.clear(name);
    await user.type(name, 'Vale Novo');
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));

    expect(await screen.findByText('Informações do pack salvas.')).toBeDefined();
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Informações do pack' })).toBeNull();
    });
  });

  it('fecha depois de salvar mesmo se o aviso de mudança refizer o formulário antes da resposta', async () => {
    // O `pack-changed` do Rust pode chegar antes da resposta do `pack_update_meta`: o nome novo
    // é relido, o formulário é refeito (a chave dele é o nome) e o diálogo ainda tem de fechar.
    let saved = makeMeta({ author: 'Kriticales' });
    const reply = deferred<unknown>();
    const { backend, row, url } = editorBackend({
      handlers: {
        pack_meta_get: () => saved,
        pack_update_meta: ({ update }) => {
          saved = makeMeta(update as Record<string, string>);
          return reply.promise;
        },
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Editar informações' }));
    const dialog = await screen.findByRole('dialog', { name: 'Informações do pack' });
    const name = await within(dialog).findByRole<HTMLInputElement>('textbox', { name: 'Nome' });
    await user.clear(name);
    await user.type(name, 'Vale Novo');
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_update_meta')).toHaveLength(1);
    });
    await backend.emit('pack-changed', { packId: row.id, areas: ['meta'], external: false });
    // O formulário é refeito com o nome gravado e, como a gravação mora no diálogo (não no
    // formulário), continua "Salvando…" até a resposta.
    await waitFor(() => {
      const remade = screen.getByRole('dialog', { name: 'Informações do pack' });
      expect(remade).not.toBe(dialog);
      expect(within(remade).getByRole('button', { name: 'Salvando…' })).toBeDefined();
    });
    reply.resolve(saved);
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Informações do pack' })).toBeNull();
    });
    expect(await screen.findByText('Informações do pack salvas.')).toBeDefined();
  });

  it('nome vazio não grava e diz o que falta', async () => {
    const { backend, url } = editorBackend();
    await openPack(url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Editar informações' }));
    const dialog = await screen.findByRole('dialog', { name: 'Informações do pack' });
    await user.clear(await within(dialog).findByRole('textbox', { name: 'Nome' }));
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));
    expect(within(dialog).getByText('Digite o nome do pack.')).toBeDefined();
    expect(backend.callsOf('pack_update_meta')).toHaveLength(0);
  });
});

/** Abre Ajustes do teste pelo menu ▾ do Testar. */
async function openTestSettings(
  choice: JavaChoice,
  pack: Record<string, unknown> = {},
  handlers: Record<string, Handler> = {},
) {
  const setup = editorBackend({
    pack,
    handlers: {
      java_choice: () => choice,
      test_profiles_save: () => makeProfilesView(),
      ...handlers,
    },
  });
  await openPack(setup.url);
  const user = userEvent.setup();
  await user.click(screen.getByRole('button', { name: 'Mais opções do teste' }));
  await user.click(
    await screen.findByRole('menuitem', { name: /Ajustes do teste neste computador/ }),
  );
  const dialog = await screen.findByRole('dialog', { name: 'Ajustes do teste neste computador' });
  return { ...setup, user, dialog };
}

describe('Ajustes do teste neste computador (T11)', () => {
  it('CA-T11-03: Forge 1.20.1 → "Automático: Java 17" e por que não o Java mais novo; axe', async () => {
    const { dialog, backend } = await openTestSettings(makeChoice(DECISIONS.forge1201));
    expect(
      await within(dialog).findByRole('option', { name: 'Automático: Java 17' }),
    ).toBeDefined();
    expect(within(dialog).getByText('Por que não o Java 25?')).toBeDefined();
    expect(dialog.textContent).toContain(
      'O Minecraft 1.17 a 1.20.4 foi feito para o Java 17. Um Java mais novo ainda não foi provado com essas versões.',
    );
    expect(backend.callsOf('java_choice')[0]?.args).toMatchObject({
      request: {
        minecraft: '1.20.1',
        loader: 'forge',
        loaderVersion: '47.3.0',
        versionJson: { kind: 'notLoaded' },
        userChoice: null,
      },
    });
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('CA-T11-03: Forge 1.7.10 → "Automático: Java 8" com o motivo do Forge antigo', async () => {
    const { dialog } = await openTestSettings(makeChoice(DECISIONS.forge1710), {
      minecraft: '1.7.10',
      loaderVersion: '10.13.4.1614',
    });
    expect(await within(dialog).findByRole('option', { name: 'Automático: Java 8' })).toBeDefined();
    expect(within(dialog).getByText('Por que não o Java 25?')).toBeDefined();
    expect(dialog.textContent).toContain(
      'O Forge 1.7.10 e 1.12.2 só abre no Java 8. A partir do Java 9 ele trava ao iniciar.',
    );
  });

  it('CA-T11-03: a versão mais nova do Minecraft → o Java mais novo, sem explicação extra', async () => {
    const { dialog } = await openTestSettings(makeChoice(DECISIONS.newest), {
      minecraft: '26.1',
      loader: null,
      loaderVersion: null,
    });
    expect(
      await within(dialog).findByRole('option', { name: 'Automático: Java 25' }),
    ).toBeDefined();
    expect(within(dialog).queryByText(/Por que não o Java/)).toBeNull();
  });

  it('grava memória e argumentos em packs.json, com aviso dos argumentos', async () => {
    const { dialog, backend, user } = await openTestSettings(makeChoice(DECISIONS.forge1201));
    await within(dialog).findByRole('option', { name: 'Automático: Java 17' });
    await user.selectOptions(
      within(dialog).getByRole('combobox', { name: 'Memória do teste' }),
      '6144',
    );
    const args = within(dialog).getByRole('textbox', { name: /Argumentos extras da JVM/ });
    await user.type(args, '-XX:+UseG1GC -XX:+UseConcMarkSweepGC');
    expect(dialog.textContent).toContain(
      '-XX:+UseConcMarkSweepGC: não existe mais no Java 17. O jogo pode não abrir.',
    );
    await user.click(within(dialog).getByRole('button', { name: 'Salvar ajustes' }));
    await waitFor(() => {
      expect(backend.callsOf('test_profiles_save')).toHaveLength(1);
    });
    // O perfil Padrão (L-08): o backend grava memória, Java e argumentos em `testSettings`.
    expect(backend.callsOf('test_profiles_save')[0]?.args).toMatchObject({
      profiles: [
        {
          id: 'default',
          memory: { mode: 'fixed', mb: 6144 },
          java: null,
          jvmArgs: '-XX:+UseG1GC -XX:+UseConcMarkSweepGC',
        },
      ],
    });
    expect(await screen.findByText('Ajustes do teste salvos.')).toBeDefined();
  });

  it.each([
    ['o teste em preparação', 'preparing'],
    ['o jogo aberto', 'running'],
    ['a busca do culpado', 'bisecting'],
  ] as const)(
    '"Recriar instância de teste…" fica bloqueado com %s e volta quando o jogo fecha',
    async (_when, state) => {
      const { backend, row, dialog } = await openTestSettings(
        makeChoice(DECISIONS.forge1201),
        {},
        {
          pack_test_settings_get: () => makeTestSettingsView({ instanceExists: true }),
        },
      );
      const button = () =>
        within(dialog).getByRole<HTMLButtonElement>('button', {
          name: 'Recriar instância de teste…',
        });
      expect(button().disabled).toBe(false);
      expect(within(dialog).queryByText('Feche o jogo antes')).toBeNull();

      await act(async () => {
        await backend.emit('game-state', makeGame(row.id, state));
      });
      await waitFor(() => {
        expect(button().disabled).toBe(true);
      });
      expect(within(dialog).getByText('Feche o jogo antes')).toBeDefined();
      expect(await axePage(document.body)).toHaveNoViolations();

      await act(async () => {
        await backend.emit('game-state', makeGame(row.id, 'exited'));
      });
      await waitFor(() => {
        expect(button().disabled).toBe(false);
      });
    },
  );

  it('o jogo de outro pack não bloqueia "Recriar instância de teste…"', async () => {
    const { backend, dialog } = await openTestSettings(
      makeChoice(DECISIONS.forge1201),
      {},
      {
        pack_test_settings_get: () => makeTestSettingsView({ instanceExists: true }),
      },
    );
    await act(async () => {
      await backend.emit('game-state', makeGame('outro-pack', 'running'));
    });
    expect(useTestStore.getState().game?.packId).toBe('outro-pack');
    expect(
      within(dialog).getByRole<HTMLButtonElement>('button', {
        name: 'Recriar instância de teste…',
      }).disabled,
    ).toBe(false);
  });

  it('sem instância, "Feche o jogo antes" não aparece: não há o que recriar', async () => {
    const { backend, row, dialog } = await openTestSettings(makeChoice(DECISIONS.forge1201));
    await act(async () => {
      await backend.emit('game-state', makeGame(row.id, 'preparing'));
    });
    expect(useTestStore.getState().game?.packId).toBe(row.id);
    const button = within(dialog).getByRole<HTMLButtonElement>('button', {
      name: 'Recriar instância de teste…',
    });
    expect(within(dialog).getByText('A instância é criada no primeiro teste.')).toBeDefined();
    expect(button.disabled).toBe(true);
    expect(within(dialog).queryByText('Feche o jogo antes')).toBeNull();
    expect(button.getAttribute('aria-describedby')).toBeNull();
  });

  it('"Recriar instância de teste…" diz o que fica e o que some, e relê o que é do pack', async () => {
    const { backend, dialog, user } = await openTestSettings(
      makeChoice(DECISIONS.forge1201),
      {},
      {
        pack_test_settings_get: () =>
          makeTestSettingsView({ instanceExists: true, hasWorlds: true }),
        instance_recreate: () => null,
      },
    );
    expect(dialog.textContent).toContain('O histórico e os opcionais escolhidos ficam.');
    await user.click(within(dialog).getByRole('button', { name: 'Recriar instância de teste…' }));
    const confirm = await screen.findByRole('alertdialog', {
      name: 'Recriar a instância de teste?',
    });
    expect(confirm.textContent).toContain(
      'O histórico de testes, travamentos e buscas do culpado e a escolha dos mods opcionais ficam.',
    );
    expect(confirm.textContent).toContain('Vale também para o mundo do teste com servidor.');
    // A captura do teste some com a instância: o que está na tela é relido.
    const before = backend.callsOf('capture_get').length;
    expect(before).toBeGreaterThan(0);
    await user.click(within(confirm).getByRole('button', { name: 'Recriar instância' }));
    await waitFor(() => {
      expect(backend.callsOf('capture_get').length).toBeGreaterThan(before);
    });
  });
});
