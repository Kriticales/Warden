/**
 * Pack aberto (T05), Mods (T06) e detalhes do item (T07), no app inteiro com o backend
 * simulado. Os critérios de aceite estão no nome de cada teste.
 */
import { EditorView } from '@codemirror/view';
import { focusManager } from '@tanstack/react-query';
import { mockWindows } from '@tauri-apps/api/mocks';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { useToastStore } from '../../components/ui/toast';
import type {
  ConfigContent,
  Inventory,
  InventoryItem,
  PackRow,
  Recovery,
} from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { deferred, ipcError, type Handler } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { renderApp } from '../../test/render';
import { makeChangeSet, makeHistory } from '../versioning/versioning.fixtures';
import {
  AE2,
  INVALID,
  makeDetails,
  makeInventory,
  makeItem,
  OUTSIDE,
  RESOURCE_PACK,
  SHADER,
  SODIUM,
} from './editor.fixtures';
import { editorBackend } from './testing';

const MENU = [
  'Mods',
  'Loja de mods',
  'Configs',
  'Problemas',
  'Sensor Sculk',
  'Histórico',
  'Exportar',
] as const;

/**
 * O jsdom não mede elementos (`offsetHeight` é 0). A lista virtualizada precisa da altura da área
 * que rola (o `<main>` do pack): nos testes com muitos itens ela tem 900 px.
 */
function giveMainAHeight() {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.id === 'conteudo' ? 900 : 0;
  });
}

afterEach(() => {
  vi.restoreAllMocks();
});

/** O menu lateral do pack. */
function sectionMenu() {
  return screen.getByRole('navigation', { name: 'Seções do pack' });
}

async function openMods(url: string) {
  renderApp(url);
  // Primeiro teste do arquivo: a carga fria dos módulos pode passar de 1 s na CI. A lista
  // está pronta quando a busca aparece (o título vem antes, enquanto o índice é lido).
  await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
  return screen.findByRole('searchbox', { name: 'Buscar no pack' });
}

describe('pack aberto (T05)', () => {
  it('CA-T05-03: abre em Mods, com o cabeçalho (nome, ← Meus packs) e exatamente as 6 seções e a Loja de mods; axe', async () => {
    const { url } = editorBackend({ pack: { unsavedFiles: 5, version: '1.4.2' } });
    await openMods(url);

    const header = screen.getByRole('banner', { name: 'Pack aberto' });
    expect(within(header).getByRole('heading', { level: 1, name: 'Vale Sereno' })).toBeDefined();
    expect(within(header).getByRole('link', { name: 'Meus packs' }).getAttribute('href')).toBe(
      '/packs',
    );
    expect(header.textContent).toContain('Minecraft 1.20.1');
    expect(header.textContent).toContain('Forge 47.3.0');
    expect(header.textContent).toContain('versão 1.4.2');
    expect(
      within(header).getByRole('button', { name: 'Salvar versão, 5 alterações não salvas' }),
    ).toBeDefined();
    expect(within(header).getByRole('button', { name: 'Editar informações' })).toBeDefined();

    const items = within(sectionMenu()).getAllByRole('listitem');
    expect(items.map((item) => item.querySelector('.secmenu__name')?.textContent)).toEqual([
      ...MENU,
    ]);
    const mods = within(sectionMenu()).getByRole('link', { name: /Mods/ });
    expect(mods.getAttribute('aria-current')).toBe('page');
    // Mods tem o contador de itens; todas as seções já têm página (Configs, Problemas,
    // Sensor Sculk, Exportar e Histórico: C-02, D-03, D-04, E-01 e V-02), nenhuma fica
    // indisponível. O Histórico conta as alterações não salvas.
    expect(within(mods).getByLabelText('4 itens')).toBeDefined();
    expect(within(sectionMenu()).getByLabelText('5 alterações não salvas')).toBeDefined();
    expect(sectionMenu().querySelectorAll('[aria-disabled="true"]')).toHaveLength(0);

    const { container } = { container: document.body };
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('CA-T05-03: fora de um pack (Meus packs) não aparece nada do pack', async () => {
    editorBackend();
    renderApp('/packs');
    await screen.findByRole('heading', { level: 1, name: 'Meus packs' }, { timeout: 10_000 });
    expect(screen.queryByRole('navigation', { name: 'Seções do pack' })).toBeNull();
    expect(screen.queryByRole('banner', { name: 'Pack aberto' })).toBeNull();
    expect(screen.queryByText('Salvar versão')).toBeNull();
  });

  it('erro ao abrir o pack: diz o que falhou (A-01), com ← Meus packs e "Tentar de novo"', async () => {
    let fail = true;
    let row: PackRow | null = null;
    const setup = editorBackend({
      handlers: {
        pack_get: () => (fail ? ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' })) : row),
      },
    });
    row = setup.row;
    const user = userEvent.setup();
    renderApp(setup.url);
    const retry = await screen.findByRole(
      'button',
      { name: 'Tentar de novo' },
      { timeout: 10_000 },
    );
    expect(
      within(screen.getByRole('alert')).getByText('Não foi possível abrir o pack.'),
    ).toBeDefined();
    expect(screen.getByRole('link', { name: /Meus packs/ })).toBeDefined();
    fail = false;
    await user.click(retry);
    expect(await screen.findByRole('heading', { level: 1, name: 'Mods' })).toBeDefined();
  });

  it('erro ao ler os itens: diz o que falhou (A-01), mantém o título Mods e "Tentar de novo"', async () => {
    let fail = true;
    const { url } = editorBackend({
      handlers: {
        inventory_list: () =>
          fail
            ? ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' }))
            : makeInventory([SODIUM]),
      },
    });
    const user = userEvent.setup();
    renderApp(url);
    const retry = await screen.findByRole(
      'button',
      { name: 'Tentar de novo' },
      { timeout: 10_000 },
    );
    expect(
      within(screen.getByRole('alert')).getByText('Não foi possível ler os itens do pack.'),
    ).toBeDefined();
    expect(screen.getByRole('heading', { level: 1, name: 'Mods' })).toBeDefined();
    fail = false;
    await user.click(retry);
    expect(await screen.findByRole('button', { name: SODIUM.name })).toBeDefined();
  });

  it('pasta sumida: diz por quê e o caminho, sem o menu do pack', async () => {
    const { url } = editorBackend({ pack: { status: 'folderMissing', path: 'C:/Packs/sumiu' } });
    renderApp(url);
    expect(
      await screen.findByText('A pasta deste pack não foi encontrada', {}, { timeout: 10_000 }),
    ).toBeDefined();
    expect(screen.getByText('C:/Packs/sumiu')).toBeDefined();
    expect(screen.queryByRole('navigation', { name: 'Seções do pack' })).toBeNull();
  });

  it('CA-T05-01: o que mudou no disco aparece ao voltar para a janela e com pack-changed', async () => {
    let inventory = makeInventory([SODIUM]);
    const { backend, url, row } = editorBackend({ handlers: { inventory_list: () => inventory } });
    await openMods(url);
    expect(screen.getByRole('button', { name: 'Sodium' })).toBeDefined();

    // Alguém mudou o pack por fora; voltar ao Warden relê o disco.
    inventory = makeInventory([SODIUM, AE2]);
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(await screen.findByRole('button', { name: 'Applied Energistics 2' })).toBeDefined();
    act(() => {
      focusManager.setFocused(undefined);
    });

    // E o evento pack-changed (escrita do Warden) também.
    inventory = makeInventory([AE2]);
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['inventory'], external: false }),
    );
    await waitFor(() => {
      expect(screen.queryByRole('button', { name: 'Sodium' })).toBeNull();
    });
  });

  it('CA-T05-01 (A-05): mudança externa recarrega a seção aberta, sem trocar de seção, e avisa', async () => {
    let inventory = makeInventory([SODIUM]);
    const { backend, url, row } = editorBackend({ handlers: { inventory_list: () => inventory } });
    await openMods(url);
    // O vigia da pasta é ligado ao abrir o pack.
    expect(backend.callsOf('pack_watch_start').map((call) => call.args.packId)).toEqual([row.id]);

    inventory = makeInventory([SODIUM, AE2]);
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['inventory'], external: true }),
    );

    expect(await screen.findByRole('button', { name: 'Applied Energistics 2' })).toBeDefined();
    expect(screen.getByRole('heading', { level: 1, name: 'Mods' })).toBeDefined();
    expect(await screen.findByText('O pack foi alterado fora do Warden')).toBeDefined();
    expect(screen.getByText('A tela mostra o que está no disco agora.')).toBeDefined();
  });

  it('A-05: mudança externa relê o cabeçalho (nome, versões, alterações) e nota a pasta sumida', async () => {
    let row: PackRow | undefined;
    // O backend devolve sempre a linha atual do pack, a que o teste troca.
    const opened = editorBackend({
      pack: { version: '1.4.2' },
      handlers: { pack_get: () => row, packs_list: () => (row ? [row] : []) },
    });
    const { backend, url } = opened;
    row = opened.row;
    await openMods(url);
    const header = screen.getByRole('banner', { name: 'Pack aberto' });
    expect(within(header).getByRole('heading', { level: 1, name: 'Vale Sereno' })).toBeDefined();

    // Outro programa editou o pack.toml (o vigia manda Meta e Inventário) e mais 3 arquivos.
    row = {
      ...row,
      name: 'Vale Sombrio',
      minecraft: '1.20.4',
      loaderVersion: '49.0.30',
      version: '1.5.0',
      unsavedFiles: 3,
    };
    await act(() =>
      backend.emit('pack-changed', {
        packId: opened.row.id,
        areas: ['meta', 'inventory'],
        external: true,
      }),
    );
    expect(
      await within(header).findByRole('heading', { level: 1, name: 'Vale Sombrio' }),
    ).toBeDefined();
    expect(header.textContent).toContain('Minecraft 1.20.4');
    expect(header.textContent).toContain('Forge 49.0.30');
    expect(header.textContent).toContain('versão 1.5.0');
    expect(
      within(header).getByRole('button', { name: 'Salvar versão, 3 alterações não salvas' }),
    ).toBeDefined();

    // A pasta do pack foi apagada: o vigia manda todas as áreas.
    row = { ...row, status: 'folderMissing' };
    await act(() =>
      backend.emit('pack-changed', {
        packId: opened.row.id,
        areas: ['inventory', 'configs', 'meta', 'history'],
        external: true,
      }),
    );
    expect(await screen.findByText('A pasta deste pack não foi encontrada')).toBeDefined();
    expect(screen.queryByRole('navigation', { name: 'Seções do pack' })).toBeNull();
  });

  describe('acab-30: o pack fica ilegível com uma config digitada e não salva', () => {
    const FILE = 'config/create-common.toml';
    const SAVED = 'maxRotationSpeed = 256\n';
    const UNREADABLE = 'Não foi possível ler este pack';
    const failure = () => ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' }));

    /** Digita em Configs; `breakPack` e `fixPack` mudam o pack por fora, com o aviso do vigia. */
    async function typeInConfigs() {
      let broken: (() => unknown) | null = null;
      let breaksOnWrite = false;
      let writes = false;
      const opened = editorBackend({
        handlers: {
          pack_get: () => (broken ? broken() : opened.row),
          // Com o pack fora do ar, nada dele se relê.
          config_tree: ({ origin }) =>
            broken
              ? failure()
              : {
                  available: origin === 'pack',
                  files:
                    origin === 'pack'
                      ? [{ path: FILE, size: 10, modifiedAtMs: 1, binary: false }]
                      : [],
                  truncated: false,
                },
          config_read: () =>
            broken
              ? failure()
              : ({
                  path: FILE,
                  text: SAVED,
                  hash: 'h1',
                  size: SAVED.length,
                  lineEnding: 'lf',
                  readOnly: null,
                  modifiedAtMs: 1,
                } satisfies ConfigContent),
          config_write: () => {
            if (writes) return { hash: 'h2', size: SAVED.length, changed: true };
            if (breaksOnWrite) broken = () => ({ ...opened.row, status: 'folderMissing' });
            return failure();
          },
        },
      });
      const { backend, row, url } = opened;
      mockWindows('main');
      renderApp(`${url}/configs?arquivo=${FILE}`);
      const textbox = await screen.findByRole(
        'textbox',
        { name: `Conteúdo de ${FILE}` },
        { timeout: 10_000 },
      );
      const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
      act(() => {
        view?.dispatch({ changes: { from: view.state.doc.length, insert: 'meu = 1' } });
      });
      expect(await screen.findByText(/ainda não salvas?/)).toBeDefined();
      const change = (answer: typeof broken) => {
        broken = answer;
        return act(() =>
          backend.emit('pack-changed', {
            packId: row.id,
            areas: ['meta', 'configs'],
            external: true,
          }),
        );
      };
      return {
        backend,
        row,
        breakPack: (answer: () => unknown = () => ({ ...row, status: 'invalidPack' })) =>
          change(answer),
        fixPack: () => change(null),
        /** A pasta some sem o vigia avisar: quem descobre é a gravação. */
        breakOnWrite: () => {
          breaksOnWrite = true;
        },
        /** A gravação volta a dar certo. */
        fixWrite: () => {
          writes = true;
        },
      };
    }

    /** Só o aviso está à vista e ao alcance: a moldura do pack fica escondida. */
    function expectOnlyNotice() {
      expect(screen.queryByRole('navigation', { name: 'Seções do pack' })).toBeNull();
      expect(screen.queryByRole('banner', { name: 'Pack aberto' })).toBeNull();
      expect(screen.queryByRole('textbox', { name: `Conteúdo de ${FILE}` })).toBeNull();
      expect(document.querySelectorAll('#conteudo')).toHaveLength(1);
      expect(screen.getByRole('main').id).toBe('conteudo');
    }

    async function expectTyped() {
      const textbox = await screen.findByRole('textbox', { name: `Conteúdo de ${FILE}` });
      expect(textbox.textContent).toContain('meu = 1');
      expect(screen.getByText(/ainda não salvas?/)).toBeDefined();
      expect(sectionMenu()).toBeDefined();
      expect(document.querySelectorAll('#conteudo')).toHaveLength(1);
    }

    it('pack.toml ilegível: mostra o aviso e, quando o pack volta, o texto continua lá', async () => {
      const { breakPack, fixPack } = await typeInConfigs();
      await breakPack();
      expect(await screen.findByText(UNREADABLE)).toBeDefined();
      expectOnlyNotice();
      expect(await axePage(document.body)).toHaveNoViolations();

      await fixPack();
      await waitFor(() => {
        expect(screen.queryByText(UNREADABLE)).toBeNull();
      });
      await expectTyped();
    });

    it('a releitura do pack falha: mostra o erro e, quando ela volta, o texto continua lá', async () => {
      const { breakPack, fixPack } = await typeInConfigs();
      await breakPack(failure);
      expect(await screen.findByText('Não foi possível abrir o pack.')).toBeDefined();
      expectOnlyNotice();

      await fixPack();
      await waitFor(() => {
        expect(screen.queryByText('Não foi possível abrir o pack.')).toBeNull();
      });
      await expectTyped();
    });

    it('a pasta some: mostra o aviso e mantém o texto quando a pasta volta', async () => {
      const { breakPack, fixPack, row } = await typeInConfigs();
      await breakPack(() => ({ ...row, status: 'folderMissing' }));
      expect(await screen.findByText('A pasta deste pack não foi encontrada')).toBeDefined();
      expectOnlyNotice();

      await fixPack();
      await expectTyped();
    });

    it('Salvar e fechar com o pack ilegível avisa se a gravação falha e mantém o texto', async () => {
      const user = userEvent.setup();
      const { backend, breakPack, fixPack } = await typeInConfigs();
      await breakPack();
      await screen.findByText(UNREADABLE);

      await act(() => backend.emit('tauri://close-requested', null));
      const closing = await screen.findByRole('alertdialog');
      await user.click(within(closing).getByRole('button', { name: 'Salvar e fechar' }));

      const title = 'Não foi possível salvar create-common.toml.';
      const notice = await screen.findByText(title, { selector: '.toast strong' });
      expect(notice.closest('[hidden]')).toBeNull();
      expect(useToastStore.getState().toasts).toContainEqual(
        expect.objectContaining({ title, kind: 'danger', persistent: true }),
      );
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect(backend.callsOf('config_write')).toHaveLength(1);
      await fixPack();
      await expectTyped();
    });

    it('a gravação que descobre a pasta sumida também avisa, uma vez', async () => {
      const user = userEvent.setup();
      const { backend, breakOnWrite, fixPack } = await typeInConfigs();
      breakOnWrite();
      await act(() => backend.emit('tauri://close-requested', null));
      const closing = await screen.findByRole('alertdialog');
      await user.click(within(closing).getByRole('button', { name: 'Salvar e fechar' }));

      await screen.findByText('A pasta deste pack não foi encontrada');
      const title = 'Não foi possível salvar create-common.toml.';
      const notice = await screen.findByText(title, { selector: '.toast strong' });
      expect(notice.closest('[hidden]')).toBeNull();
      expect(useToastStore.getState().toasts.filter((toast) => toast.title === title)).toHaveLength(
        1,
      );
      await fixPack();
      await expectTyped();
    });

    it('o aviso da falha não se repete e sai quando a gravação dá certo', async () => {
      const user = userEvent.setup();
      const { backend, breakPack, fixPack, fixWrite } = await typeInConfigs();
      await breakPack();
      await screen.findByText(UNREADABLE);

      const title = 'Não foi possível salvar create-common.toml.';
      const notices = () =>
        useToastStore.getState().toasts.filter((toast) => toast.title === title);
      const saveAndClose = async (writesSoFar: number) => {
        await act(() => backend.emit('tauri://close-requested', null));
        const closing = await screen.findByRole('alertdialog');
        await user.click(within(closing).getByRole('button', { name: 'Salvar e fechar' }));
        await waitFor(() => {
          expect(screen.queryByRole('alertdialog')).toBeNull();
        });
        expect(backend.callsOf('config_write')).toHaveLength(writesSoFar);
      };

      await saveAndClose(1);
      await waitFor(() => {
        expect(notices()).toHaveLength(1);
      });
      const first = notices()[0]?.id;
      await saveAndClose(2);
      await waitFor(() => {
        expect(notices().map((toast) => toast.id)).not.toContain(first);
      });
      await waitFor(() => {
        expect(notices()).toHaveLength(1);
      });

      await fixPack();
      fixWrite();
      await saveAndClose(3);
      await waitFor(() => {
        expect(notices()).toHaveLength(0);
      });
    });

    it('com o aviso na tela, fechar a janela e sair do pack ainda perguntam pelo texto', async () => {
      const user = userEvent.setup();
      const { backend, breakPack, fixPack } = await typeInConfigs();
      await breakPack();
      await screen.findByText(UNREADABLE);

      await act(() => backend.emit('tauri://close-requested', null));
      const closing = await screen.findByRole('alertdialog');
      expect(within(closing).getByRole('button', { name: 'Salvar e fechar' })).toBeDefined();
      await user.click(within(closing).getByRole('button', { name: 'Continuar editando' }));
      await waitFor(() => {
        expect(screen.queryByRole('alertdialog')).toBeNull();
      });

      await user.click(screen.getByRole('link', { name: 'Meus packs' }));
      const leaving = await screen.findByRole('alertdialog');
      await user.click(within(leaving).getByRole('button', { name: 'Continuar editando' }));
      await fixPack();
      await expectTyped();
    });

    it('Ctrl+S com o aviso na tela abre as diferenças, que podem ser fechadas', async () => {
      const user = userEvent.setup();
      const { backend, breakPack, fixPack } = await typeInConfigs();
      await breakPack();
      await screen.findByText(UNREADABLE);

      await user.keyboard('{Control>}s{/Control}');
      const dialog = await screen.findByRole('dialog', { name: /create-common\.toml/ });
      await user.click(within(dialog).getByRole('button', { name: 'Continuar editando' }));
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).toBeNull();
      });
      expect(backend.callsOf('config_write')).toHaveLength(0);
      await fixPack();
      await expectTyped();
    });
  });

  it('A-05: config editada por fora relê as alterações não salvas do Histórico, sem sair dele', async () => {
    let history = makeHistory({ lastVersion: '1.4.2' });
    const { backend, row } = editorBackend({
      pack: { version: '1.4.2' },
      handlers: { history_get: () => history },
    });
    renderApp(`/packs/${row.id}/historico`);
    expect(
      await screen.findByText('Nada mudou desde a versão 1.4.2.', {}, { timeout: 10_000 }),
    ).toBeDefined();

    history = makeHistory({
      lastVersion: '1.4.2',
      unsaved: makeChangeSet({ configs: ['config/create-common.toml'] }),
    });
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['configs'], external: true }),
    );

    expect(await screen.findByText('config/create-common.toml')).toBeDefined();
    expect(screen.queryByText('Nada mudou desde a versão 1.4.2.')).toBeNull();
    expect(screen.getByRole('heading', { level: 1, name: 'Histórico' })).toBeDefined();
  });

  it('f-configs-1: o aviso do options.txt aparece em Mods sem ler nem comparar as configs', async () => {
    const user = userEvent.setup();
    const { backend, row, url } = editorBackend({
      // Outro pack: "Agora não" vale até o app fechar, e os outros testes usam o de sempre.
      pack: { id: '0f8b1c52-6d1e-4a57-9a53-3c1f5e7a9b10' },
      handlers: {
        config_tree: (args) => ({
          available: args.origin === 'pack',
          files: [{ path: 'options.txt', size: 10, modifiedAtMs: 1, binary: false }],
          truncated: false,
        }),
        history_get: () => makeHistory({ lastVersion: '1.4.2' }),
      },
    });
    const configsChanged = () =>
      act(() =>
        backend.emit('pack-changed', { packId: row.id, areas: ['configs'], external: true }),
      );
    const looked = () => backend.callsOf('config_personal_in_pack').length;
    const banner = 'O options.txt agora fica só neste computador';
    await openMods(url);
    expect(await screen.findByRole('region', { name: banner })).toBeDefined();
    expect(backend.callsOf('config_overview')).toHaveLength(0);

    // Onde a faixa não aparece, nem a consulta pequena é feita; de volta a Mods, é.
    const inMods = looked();
    await user.click(within(sectionMenu()).getByRole('link', { name: /Histórico/ }));
    await screen.findByRole('heading', { level: 1, name: 'Histórico' });
    expect(screen.queryByRole('region', { name: banner })).toBeNull();
    await configsChanged();
    expect(looked()).toBe(inMods);
    await user.click(within(sectionMenu()).getByRole('link', { name: /Mods/ }));
    const again = await screen.findByRole('region', { name: banner });
    await waitFor(() => {
      expect(looked()).toBeGreaterThan(inMods);
    });

    // Depois de "Agora não", não há o que decidir.
    await user.click(within(again).getByRole('button', { name: 'Agora não' }));
    expect(screen.queryByRole('region', { name: banner })).toBeNull();
    const postponed = looked();
    await configsChanged();
    expect(looked()).toBe(postponed);
    expect(backend.callsOf('config_overview')).toHaveLength(0);
  });

  it('A-05: mod editado por fora relê a prévia do Exportar, sem sair dele', async () => {
    let unsavedChanges = false;
    const { backend, row } = editorBackend({
      handlers: {
        export_preview: () => ({
          files: [],
          folders: [],
          bytes: 0,
          references: 0,
          preflight: { hygiene: [], unsavedChanges, diagnosticErrors: null },
        }),
      },
    });
    renderApp(`/packs/${row.id}/exportar`);
    expect(
      await screen.findByText(
        'Sem alterações não salvas: a exportação é igual à última versão salva.',
        {},
        { timeout: 10_000 },
      ),
    ).toBeDefined();

    unsavedChanges = true;
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['inventory'], external: true }),
    );

    expect(await screen.findByText(/^Há alterações não salvas/)).toBeDefined();
    expect(screen.getByRole('heading', { level: 1, name: 'Exportar' })).toBeDefined();
  });

  it('A-05: escrita do próprio Warden recarrega, mas não mostra o aviso de mudança externa', async () => {
    let inventory = makeInventory([SODIUM]);
    const { backend, url, row } = editorBackend({ handlers: { inventory_list: () => inventory } });
    await openMods(url);

    inventory = makeInventory([AE2]);
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['inventory'], external: false }),
    );

    await waitFor(() => {
      expect(screen.queryByRole('button', { name: 'Sodium' })).toBeNull();
    });
    expect(screen.queryByText('O pack foi alterado fora do Warden')).toBeNull();
  });

  it('A-05: mudança externa de outro pack não avisa; sair do pack desliga o vigia', async () => {
    const { backend, url, row } = editorBackend();
    const view = renderApp(url);
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    await act(() =>
      backend.emit('pack-changed', { packId: 'outro-pack', areas: ['inventory'], external: true }),
    );
    expect(screen.queryByText('O pack foi alterado fora do Warden')).toBeNull();

    view.unmount();
    await waitFor(() => {
      expect(backend.callsOf('pack_watch_stop').map((call) => call.args.packId)).toEqual([row.id]);
    });
  });
});

describe('Mods (T06)', () => {
  it('uma lista agrupada por tipo, com versão legível e fonte; nunca um ID (CA-T06-02); axe', async () => {
    const { url } = editorBackend();
    await openMods(url);
    expect(screen.getByText('4 itens: 2 mods, 1 resource pack e 1 shader.')).toBeDefined();
    for (const group of ['Mods', 'Resource packs', 'Shaders']) {
      expect(screen.getByRole('button', { name: group, expanded: true })).toBeDefined();
    }
    const modsTable = screen.getByRole('table', { name: 'Itens do pack: Mods' });
    const sodium = within(modsTable).getByRole('button', { name: 'Sodium' }).closest('tr');
    expect(sodium?.textContent).toContain('0.8.13+mc1.21.1');
    expect(sodium?.textContent).toContain('Modrinth');
    expect(sodium?.textContent).toContain('Fixado');
    const ae2 = within(modsTable)
      .getByRole('button', { name: 'Applied Energistics 2' })
      .closest('tr');
    expect(ae2?.textContent).toContain('appliedenergistics2-forge-15.4.10');
    expect(ae2?.textContent).toContain('CurseForge');

    // Dados reais: ID da versão do Modrinth, projeto e file-id da CurseForge não aparecem.
    const text = document.body.textContent;
    for (const id of ['SMxNOGZ6', 'AANobbMI', '7148487', '223794']) {
      expect(text).not.toContain(id);
    }
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('CA-T06-01: 1 arquivo inválido entre 100 vira uma linha com erro e o resto aparece', async () => {
    const good = Array.from({ length: 99 }, (_, index) =>
      makeItem({ name: `Mod ${String(index).padStart(2, '0')}` }),
    );
    giveMainAHeight();
    const { url } = editorBackend({ inventory: makeInventory([...good, INVALID]) });
    await openMods(url);
    expect(screen.getByText('100 itens: 100 mods.')).toBeDefined();
    expect(screen.getByText('1 arquivo do pack não pôde ser lido.')).toBeDefined();
    const table = screen.getByRole('table', { name: 'Itens do pack: Mods' });
    expect(table.getAttribute('aria-rowcount')).toBe('101');
    expect(within(table).getByRole('button', { name: 'Mod 00' })).toBeDefined();

    // Só os inválidos: o arquivo com o erro e as ações Ver erro e Abrir no editor de texto.
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Mostrar só os itens com problema (1)' }));
    const row = screen.getByRole('button', { name: 'mods/sodium-extra.pw.toml' }).closest('tr');
    expect(row?.textContent).toContain('Arquivo inválido');
    await user.click(within(row as HTMLElement).getByRole('button', { name: 'Ver erro' }));
    const dialog = await screen.findByRole('dialog', { name: 'Erro em mods/sodium-extra.pw.toml' });
    expect(dialog.textContent).toContain('falta fechar as aspas');
  });

  it('com 500 itens só as linhas visíveis vão para o DOM (lista virtualizada)', async () => {
    const many = Array.from({ length: 500 }, (_, index) =>
      makeItem({ name: `Item ${String(index).padStart(3, '0')}` }),
    );
    giveMainAHeight();
    const { url } = editorBackend({ inventory: makeInventory(many) });
    await openMods(url);
    const table = screen.getByRole('table', { name: 'Itens do pack: Mods' });
    expect(table.getAttribute('aria-rowcount')).toBe('501');
    const rendered = table.querySelectorAll('tbody tr.modrow').length;
    expect(rendered).toBeGreaterThan(10);
    expect(rendered).toBeLessThan(80);
  });

  it('busca e filtros (caixas de seleção); sem resultado oferece limpar', async () => {
    const { url } = editorBackend({
      inventory: makeInventory([SODIUM, AE2, RESOURCE_PACK, SHADER, OUTSIDE]),
    });
    await openMods(url);
    const user = userEvent.setup();
    await user.type(screen.getByRole('searchbox', { name: 'Buscar no pack' }), 'fresh');
    expect(screen.getByRole('button', { name: 'Fresh Animations' })).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Sodium' })).toBeNull();
    await user.clear(screen.getByRole('searchbox', { name: 'Buscar no pack' }));

    await user.selectOptions(screen.getByRole('combobox', { name: 'Fonte' }), 'curseforge');
    expect(screen.getByRole('button', { name: 'Applied Energistics 2' })).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Sodium' })).toBeNull();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Lado' }), 'server');
    expect(screen.getByText('Nenhum item com estes filtros')).toBeDefined();
    const [clear] = screen.getAllByRole('button', { name: 'Limpar filtros' });
    if (!clear) throw new Error('sem Limpar filtros');
    await user.click(clear);
    expect(screen.getByRole('button', { name: 'Sodium' })).toBeDefined();
  });

  it('lado na linha grava só aquele item', async () => {
    const { backend, url } = editorBackend({
      handlers: { items_set_side: () => ['mods/sodium.pw.toml'] },
    });
    await openMods(url);
    const user = userEvent.setup();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Lado de Sodium' }), 'both');
    await waitFor(() => {
      expect(backend.callsOf('items_set_side')).toHaveLength(1);
    });
    expect(backend.callsOf('items_set_side')[0]?.args).toMatchObject({
      paths: ['mods/sodium.pw.toml'],
      side: 'both',
    });
  });

  it('CA-T06-03 (interface): Alterar lado de vários manda todos numa chamada só', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        items_set_side: ({ paths }) => [...(paths as string[]), '.packwizignore'],
      },
    });
    await openMods(url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('checkbox', { name: 'Selecionar todos de Mods' }));
    const bar = screen.getByRole('region', { name: 'Ações para os selecionados' });
    expect(bar.textContent).toContain('2 selecionados');
    await user.click(within(bar).getByRole('button', { name: 'Alterar lado' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Mudar para: Só servidor' }));
    await waitFor(() => {
      expect(backend.callsOf('items_set_side')).toHaveLength(1);
    });
    expect(backend.callsOf('items_set_side')[0]?.args).toMatchObject({
      paths: ['mods/sodium.pw.toml', 'mods/applied-energistics-2.pw.toml'],
      side: 'server',
    });
  });

  it('Remover mostra quem depende do item e só remove ao confirmar', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        items_remove_plan: () => ({
          targets: [
            {
              key: SODIUM.key,
              path: SODIUM.path,
              name: 'Sodium',
              files: ['mods/sodium.pw.toml'],
            },
          ],
          dependents: [
            {
              key: 'modrinth:indium',
              path: 'mods/indium.pw.toml',
              name: 'Indium',
              needs: ['Sodium'],
              depth: 1,
            },
            {
              key: 'modrinth:extra',
              path: 'mods/extra.pw.toml',
              name: 'Sodium Extra',
              needs: ['Sodium'],
              depth: 1,
            },
          ],
          orphans: [],
          recovery: [{ path: SODIUM.path, way: 'history' }],
        }),
        items_remove: () => ['mods/sodium.pw.toml'],
      },
    });
    await openMods(url);
    const user = userEvent.setup();
    await user.click(screen.getByRole('checkbox', { name: 'Selecionar Sodium' }));
    await user.click(screen.getByRole('button', { name: 'Remover' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Remover Sodium?' });
    expect(
      await within(dialog).findByText(
        'Estes mods dependem dele: Indium, Sodium Extra. Sem ele, podem não funcionar.',
      ),
    ).toBeDefined();
    expect(backend.callsOf('items_remove')).toHaveLength(0);
    await user.click(within(dialog).getByRole('button', { name: 'Remover Sodium' }));
    await waitFor(() => {
      expect(backend.callsOf('items_remove')).toHaveLength(1);
    });
    expect(backend.callsOf('items_remove')[0]?.args).toMatchObject({
      paths: ['mods/sodium.pw.toml'],
    });
    await waitFor(() => {
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
  });

  describe('ui-pack-editor-4: a conferência de quem depende do item', () => {
    const NO_DEPENDENTS = 'Nenhum outro item do pack depende disso.';
    const NOT_CHECKED = 'Não foi possível conferir se outros itens do pack dependem disso.';
    const EMPTY_PLAN = { targets: [], dependents: [], orphans: [], recovery: [] };
    const failure = () => ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' }));

    async function openRemove(user: ReturnType<typeof userEvent.setup>, name: string) {
      await user.click(screen.getByRole('checkbox', { name: `Selecionar ${name}` }));
      await user.click(screen.getByRole('button', { name: 'Remover' }));
      return screen.findByRole('alertdialog', { name: `Remover ${name}?` });
    }

    it('falhou: não diz que ninguém depende, oferece tentar de novo e ainda deixa remover', async () => {
      let fail = true;
      const { url } = editorBackend({
        handlers: { items_remove_plan: () => (fail ? failure() : EMPTY_PLAN) },
      });
      await openMods(url);
      const user = userEvent.setup();
      const dialog = await openRemove(user, 'Sodium');
      const retry = await within(dialog).findByRole('button', { name: 'Tentar de novo' });
      expect(dialog.textContent).not.toContain(NO_DEPENDENTS);
      expect(within(dialog).getByText(NOT_CHECKED)).toBeDefined();
      expect(
        within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Remover Sodium' }).disabled,
      ).toBe(false);

      fail = false;
      await user.click(retry);
      expect(await within(dialog).findByText(NO_DEPENDENTS)).toBeDefined();
      expect(within(dialog).queryByRole('alert')).toBeNull();
    });

    it('não é refeita enquanto remove, e a remoção seguinte tem a sua', async () => {
      let removed = false;
      const removal = deferred<string[]>();
      const reread = deferred<Inventory>();
      const { backend, row, url } = editorBackend({
        handlers: {
          inventory_list: () => (removed ? reread.promise : makeInventory([SODIUM, AE2])),
          // Como o Rust: o plano de um caminho que já saiu do pack falha.
          items_remove_plan: ({ paths }) =>
            removed && (paths as string[]).includes(SODIUM.path) ? failure() : EMPTY_PLAN,
          items_remove: () => removal.promise,
        },
      });
      await openMods(url);
      const user = userEvent.setup();
      const dialog = await openRemove(user, 'Sodium');
      await within(dialog).findByText(NO_DEPENDENTS);
      const reads = backend.callsOf('inventory_list').length;
      await user.click(within(dialog).getByRole('button', { name: 'Remover Sodium' }));
      await within(dialog).findByRole('button', { name: 'Removendo…' });
      // O Rust apaga os arquivos, avisa que o pack mudou e só então responde.
      removed = true;
      await act(async () => {
        await backend.emit('pack-changed', {
          packId: row.id,
          areas: ['inventory'],
          external: false,
        });
        removal.resolve([SODIUM.path]);
      });
      // A lista já está sendo relida: o plano, da mesma área, também teria sido.
      await waitFor(() => {
        expect(backend.callsOf('inventory_list').length).toBeGreaterThan(reads);
      });
      expect(within(dialog).getByText(NO_DEPENDENTS)).toBeDefined();

      await act(async () => {
        reread.resolve(makeInventory([AE2]));
        await reread.promise;
      });
      await waitFor(() => {
        expect(screen.queryByRole('alertdialog')).toBeNull();
      });
      expect(backend.callsOf('items_remove_plan')).toHaveLength(1);

      const next = await openRemove(user, 'Applied Energistics 2');
      expect(await within(next).findByText(NO_DEPENDENTS)).toBeDefined();
      expect(backend.callsOf('items_remove_plan')).toHaveLength(2);
    });

    it('é refeita quando a remoção falha', async () => {
      const { backend, url } = editorBackend({
        handlers: { items_remove_plan: () => EMPTY_PLAN, items_remove: failure },
      });
      await openMods(url);
      const user = userEvent.setup();
      const dialog = await openRemove(user, 'Sodium');
      await within(dialog).findByText(NO_DEPENDENTS);
      await user.click(within(dialog).getByRole('button', { name: 'Remover Sodium' }));
      expect(await within(dialog).findByRole('alert')).toBeDefined();
      await waitFor(() => {
        expect(backend.callsOf('items_remove_plan')).toHaveLength(2);
      });
    });
  });

  describe('como o item removido volta (T06, ADR-0081)', () => {
    const HOMEMADE = makeItem({
      key: 'path:mods/caseiro.jar',
      path: 'mods/caseiro.jar',
      name: 'caseiro.jar',
      fileName: 'caseiro.jar',
      source: 'local',
      sideEditable: false,
      projectId: null,
      sourceVersionId: null,
    });
    const NOT_CHECKED =
      'O que você mesmo colocou no pack e nenhuma versão salva guarda vai para a Lixeira do sistema.';

    /** Como o Rust: o plano de um caminho que não está no pack falha. */
    function planOf(paths: string[], ways: Record<string, Recovery>, inPack = paths) {
      if (paths.some((path) => !inPack.includes(path))) {
        return ipcError(makeAppError({ domain: 'project', code: 'ITEM_NOT_FOUND' }));
      }
      return {
        targets: paths.map((path) => ({ key: path, path, name: path, files: [path] })),
        dependents: [],
        orphans: [],
        recovery: paths.map((path) => ({ path, way: ways[path] })),
      };
    }

    async function openRemove(names: string[], handlers: Record<string, Handler>) {
      const { backend, url } = editorBackend({
        inventory: makeInventory([SODIUM, AE2, HOMEMADE]),
        handlers,
      });
      await openMods(url);
      const user = userEvent.setup();
      for (const name of names) {
        await user.click(screen.getByRole('checkbox', { name: `Selecionar ${name}` }));
      }
      await user.click(screen.getByRole('button', { name: 'Remover' }));
      return { backend, user, dialog: await screen.findByRole('alertdialog') };
    }

    it.each<[Recovery, string]>([
      ['history', 'O item sai do pack. Dá para voltar atrás pelo Histórico.'],
      [
        'trash',
        'O item sai do pack. Nenhuma versão salva guarda este arquivo como está agora, então ele vai para a Lixeira do sistema. Se este disco tiver Lixeira e o arquivo couber nela, dá para restaurar por lá.',
      ],
      [
        'addAgain',
        'O item sai do pack. Nenhuma versão salva guarda este item como está agora. Para voltar atrás, adicione o item de novo.',
      ],
    ])('CA-T06-08: um item (%s) diz por onde volta', async (way, sentence) => {
      const { dialog } = await openRemove(['caseiro.jar'], {
        items_remove_plan: ({ paths }) => planOf(paths as string[], { [HOMEMADE.path]: way }),
      });
      expect(await within(dialog).findByText(sentence)).toBeDefined();
      if (way !== 'history') expect(dialog.textContent).not.toContain('pelo Histórico');
      expect(dialog.textContent.includes('(vai para a Lixeira)')).toBe(way === 'trash');
    });

    it('CA-T06-08: vários itens citam o ponto de segurança e quantos vão para a Lixeira', async () => {
      const { dialog } = await openRemove(['Sodium', 'caseiro.jar'], {
        items_remove_plan: ({ paths }) =>
          planOf(paths as string[], { [SODIUM.path]: 'addAgain', [HOMEMADE.path]: 'trash' }),
      });
      expect(
        await within(dialog).findByText(
          'Os itens saem do pack. Antes, o Warden cria um ponto de segurança: dá para voltar atrás pelo Histórico. 1 arquivo que nenhuma versão salva guarda como está agora vai para a Lixeira do sistema.',
        ),
      ).toBeDefined();
      const files = within(dialog)
        .getByText('Arquivos que saem do pack')
        .closest('details')
        ?.querySelectorAll('li');
      expect([...(files ?? [])].map((file) => file.textContent)).toEqual([
        SODIUM.path,
        `${HOMEMADE.path} (vai para a Lixeira)`,
      ]);
    });

    it('sem o plano, não promete o Histórico', async () => {
      const { dialog } = await openRemove(['caseiro.jar'], {
        items_remove_plan: () => ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' })),
      });
      await within(dialog).findByRole('alert');
      expect(within(dialog).getByText(NOT_CHECKED)).toBeDefined();
      expect(dialog.textContent).not.toContain('pelo Histórico');
    });

    it('acab-67: a Lixeira recusou um de dois; tentar de novo manda só o que sobrou', async () => {
      let inPack = [SODIUM, AE2, HOMEMADE];
      const { backend, user, dialog } = await openRemove(['Sodium', 'caseiro.jar'], {
        inventory_list: () => makeInventory(inPack),
        items_remove_plan: ({ paths }) =>
          planOf(
            paths as string[],
            { [SODIUM.path]: 'history', [HOMEMADE.path]: 'trash' },
            inPack.map((item) => item.path),
          ),
        items_remove: ({ paths }) => {
          if ((paths as string[]).length === 1) {
            inPack = [AE2];
            return paths;
          }
          inPack = [AE2, HOMEMADE];
          return ipcError(
            makeAppError(
              { domain: 'project', code: 'TRASH_FAILED' },
              { params: { path: HOMEMADE.path } },
            ),
          );
        },
      });
      await within(dialog).findByText('Arquivos que saem do pack');
      await user.click(within(dialog).getByRole('button', { name: 'Remover 2 itens' }));

      const again = await within(dialog).findByRole('button', { name: 'Remover caseiro.jar' });
      expect(screen.getByRole('alertdialog', { name: 'Remover caseiro.jar?' })).toBe(dialog);
      await within(dialog).findByText(/Se este disco tiver Lixeira .* dá para restaurar por lá\./);
      // A única mensagem é a da Lixeira: o plano foi pedido só para o que sobrou.
      const alerts = within(dialog).getAllByRole('alert');
      expect(alerts).toHaveLength(1);
      expect(alerts[0]?.textContent).toContain(
        'Não foi possível mandar mods/caseiro.jar para a Lixeira.',
      );
      expect(backend.callsOf('items_remove_plan').map((call) => call.args.paths)).toEqual([
        [SODIUM.path, HOMEMADE.path],
        [HOMEMADE.path],
      ]);

      await user.click(again);
      await waitFor(() => {
        expect(screen.queryByRole('alertdialog')).toBeNull();
      });
      expect(backend.callsOf('items_remove').map((call) => call.args.paths)).toEqual([
        [SODIUM.path, HOMEMADE.path],
        [HOMEMADE.path],
      ]);
      // O que saiu na primeira tentativa também deixa a seleção.
      expect(screen.queryByRole('region', { name: 'Ações para os selecionados' })).toBeNull();
    });

    it('acab-67: outro erro depois de parte dos itens sair também deixa só o que sobrou', async () => {
      let inPack = [SODIUM, AE2, HOMEMADE];
      const { backend, user, dialog } = await openRemove(['Sodium', 'caseiro.jar'], {
        inventory_list: () => makeInventory(inPack),
        items_remove_plan: ({ paths }) =>
          planOf(
            paths as string[],
            { [SODIUM.path]: 'history', [HOMEMADE.path]: 'trash' },
            inPack.map((item) => item.path),
          ),
        // A Lixeira aceitou o arquivo, mas o índice não foi atualizado e ainda o lista.
        items_remove: () => {
          inPack = [AE2, HOMEMADE];
          return ipcError(makeAppError({ domain: 'project', code: 'INTERNAL' }));
        },
      });
      await within(dialog).findByText('Arquivos que saem do pack');
      await user.click(within(dialog).getByRole('button', { name: 'Remover 2 itens' }));

      await user.click(await within(dialog).findByRole('button', { name: 'Remover caseiro.jar' }));
      await waitFor(() => {
        expect(backend.callsOf('items_remove').map((call) => call.args.paths)).toEqual([
          [SODIUM.path, HOMEMADE.path],
          [HOMEMADE.path],
        ]);
      });
    });

    it('acab-67: erro em que nada saiu mantém os itens e as dependências marcadas', async () => {
      const { backend, user, dialog } = await openRemove(['caseiro.jar'], {
        items_remove_plan: ({ paths }) => ({
          ...planOf(paths as string[], { [HOMEMADE.path]: 'trash' }),
          orphans: [{ key: AE2.key, path: AE2.path, name: AE2.name, optionalUsers: [] }],
        }),
        items_remove: () => ipcError(makeAppError({ domain: 'project', code: 'INTERNAL' })),
      });
      await user.click(await within(dialog).findByRole('checkbox', { name: AE2.name }));
      await user.click(within(dialog).getByRole('button', { name: /^Remover/ }));

      await within(dialog).findByRole('alert');
      expect(backend.callsOf('items_remove')).toHaveLength(1);
      expect(screen.getByRole('alertdialog', { name: 'Remover caseiro.jar?' })).toBe(dialog);
      const orphan = await within(dialog).findByRole('checkbox', { name: AE2.name });
      expect(orphan).toHaveProperty('checked', true);
    });
  });

  it('arquivos fora do índice: aviso com "Incluir no pack"', async () => {
    const { backend, url } = editorBackend({
      inventory: makeInventory([SODIUM, OUTSIDE]),
      handlers: { inventory_include_outside: () => null },
    });
    await openMods(url);
    expect(screen.getByText('1 arquivo está na pasta, mas fora do índice do pack.')).toBeDefined();
    const row = screen.getByRole('button', { name: OUTSIDE.name }).closest('tr');
    expect(row?.textContent).toContain('Fora do índice');
    await userEvent.setup().click(screen.getByRole('button', { name: 'Incluir no pack' }));
    await waitFor(() => {
      expect(backend.callsOf('inventory_include_outside')).toHaveLength(1);
    });
  });

  it('vazio: "Nenhum mod ainda" com o Minecraft e o loader do pack; axe', async () => {
    const { url } = editorBackend({ inventory: makeInventory([]) });
    renderApp(url);
    expect(
      await screen.findByRole('heading', { name: 'Nenhum mod ainda' }, { timeout: 10_000 }),
    ).toBeDefined();
    expect(
      screen.getByText(/O pack Vale Sereno é para Minecraft 1\.20\.1 com Forge 47\.3\.0\./),
    ).toBeDefined();
    // Centralizado na área da seção, numa coluna larga (relato do dono, issue #1).
    const empty = screen.getByRole('heading', { name: 'Nenhum mod ainda' }).closest('.empty');
    expect(empty?.classList.contains('empty--center')).toBe(true);
    expect(empty?.parentElement?.classList.contains('content--wide')).toBe(true);
    expect(await axePage(document.body)).toHaveNoViolations();
  });
});

describe('detalhes do item (T07)', () => {
  async function openDetails(item: InventoryItem, handlers: Parameters<typeof editorBackend>[0]) {
    const setup = editorBackend(handlers);
    await openMods(setup.url);
    await userEvent.setup().click(screen.getByRole('button', { name: item.name }));
    const drawer = await screen.findByRole('dialog', { name: 'Detalhes do mod' });
    return { ...setup, drawer };
  }

  it('abre num painel lateral sem sair da lista, com versão, arquivo, hash e lado; axe', async () => {
    const { drawer } = await openDetails(SODIUM, {
      handlers: {
        item_details: () =>
          makeDetails(SODIUM, {
            authors: ['jellysquid3', 'IMS'],
            pageUrl: 'https://modrinth.com/mod/sodium',
            description: '# Sodium\n\nDeixa o jogo **mais leve**.',
            version: {
              number: '0.8.13+mc1.21.1',
              gameVersions: ['1.21.1'],
              loaders: ['fabric'],
              published: '2026-09-12T10:00:00Z',
              fileName: 'sodium-fabric-0.8.13+mc1.21.1.jar',
              sizeBytes: 1_258_291,
            },
            changelog: '- Corrige um travamento',
          }),
      },
    });
    // A lista continua atrás do painel (escondida do leitor de tela enquanto ele está aberto).
    expect(screen.getByRole('heading', { level: 1, name: 'Mods', hidden: true })).toBeDefined();
    expect(drawer.textContent).toContain('por jellysquid3, IMS');
    expect(within(drawer).getByRole('button', { name: 'Abrir página' })).toBeDefined();
    expect(await within(drawer).findByText('mais leve')).toBeDefined();
    expect(drawer.textContent).toContain('Minecraft 1.21.1 · fabric');
    expect(drawer.textContent).toContain('sodium-fabric-0.8.13+mc1.21.1.jar · 1,2 MB');
    // O tamanho não quebra no meio; o hash fica numa linha, abreviado, com o completo no
    // `title` e Copiar ao lado (P3).
    expect(within(drawer).getByText('· 1,2 MB').classList.contains('itemsize')).toBe(true);
    const hash = within(drawer).getByText('8614a374…8e823f7e');
    expect(hash.getAttribute('title')).toBe(
      '8614a374593698069a80ac74de8cd9c28f3928d16819a0e0d6320b538e823f7e',
    );
    const user = userEvent.setup();
    await user.click(within(drawer).getByRole('button', { name: 'Copiar' }));
    expect(await within(drawer).findByRole('button', { name: 'Copiado' })).toBeDefined();
    expect(await navigator.clipboard.readText()).toBe(
      '8614a374593698069a80ac74de8cd9c28f3928d16819a0e0d6320b538e823f7e',
    );
    expect(within(drawer).getByRole<HTMLSelectElement>('combobox', { name: 'Lado' }).value).toBe(
      'client',
    );
    expect(within(drawer).getByText('Novidades da versão 0.8.13+mc1.21.1')).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('Esc fecha os detalhes e o foco volta à linha do mod que os abriu (A-01)', async () => {
    const { url } = editorBackend({ handlers: { item_details: () => makeDetails(SODIUM) } });
    const user = userEvent.setup();
    renderApp(url);
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    const row = screen.getByRole('button', { name: SODIUM.name });
    row.focus();
    await user.keyboard('{Enter}');
    await screen.findByRole('dialog', { name: 'Detalhes do mod' });
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Detalhes do mod' })).toBeNull();
    });
    // O painel abre por estado (clique na linha): sem a A-01 o foco ia para o <body>.
    await waitFor(() => {
      expect(document.activeElement).toBe(screen.getByRole('button', { name: SODIUM.name }));
    });
  });

  it('CA-T07-01: descrição com <script> e onerror= não executa código', async () => {
    const flag = { ran: false };
    Object.assign(window, { wardenXss: flag });
    const html =
      '<p>Mod de teste</p><script>window.wardenXss.ran = true</script>' +
      '<img src="x" onerror="window.wardenXss.ran = true"><a href="javascript:alert(1)">link</a>';
    const { drawer } = await openDetails(AE2, {
      handlers: {
        item_details: () =>
          makeDetails(AE2, { description: html, descriptionFormat: 'html', source: 'live' }),
      },
    });
    expect(await within(drawer).findByText('Mod de teste')).toBeDefined();
    expect(drawer.querySelector('script')).toBeNull();
    expect(drawer.querySelector('[onerror]')).toBeNull();
    expect(drawer.querySelector('a[href^="javascript"]')).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(flag.ran).toBe(false);
  });

  it('CA-T07-02: CurseForge sem internet avisa e ainda mostra nome, arquivo, lado e hash', async () => {
    const { drawer } = await openDetails(AE2, {
      handlers: {
        item_details: () =>
          makeDetails(AE2, {
            source: 'offline',
            file: {
              fileName: 'appliedenergistics2-forge-15.4.10.jar',
              hashFormat: 'sha1',
              hash: 'ac255a120499f79f8deade474da09e3c00ff9bad',
              url: null,
            },
          }),
      },
    });
    expect(await within(drawer).findByText('Detalhes indisponíveis sem internet')).toBeDefined();
    expect(drawer.textContent).toContain('Applied Energistics 2');
    expect(drawer.textContent).toContain('appliedenergistics2-forge-15.4.10.jar');
    expect(within(drawer).getByTitle('ac255a120499f79f8deade474da09e3c00ff9bad')).toBeDefined();
    expect(within(drawer).getByRole<HTMLSelectElement>('combobox', { name: 'Lado' }).value).toBe(
      'both',
    );
  });

  it('CA-T07-02: Modrinth sem internet abre do cache e diz de onde veio', async () => {
    const { drawer } = await openDetails(SODIUM, {
      handlers: {
        item_details: () => makeDetails(SODIUM, { source: 'cache', description: 'Do cache.' }),
      },
    });
    expect(
      await within(drawer).findByText(
        'Mostrando os dados guardados neste computador (sem internet agora).',
      ),
    ).toBeDefined();
    expect(await within(drawer).findByText('Do cache.')).toBeDefined();
  });

  it('Remover a partir dos detalhes abre a mesma confirmação', async () => {
    await openDetails(SODIUM, {
      handlers: {
        item_details: () => makeDetails(SODIUM),
        items_remove_plan: () => ({ targets: [], dependents: [], orphans: [], recovery: [] }),
      },
    });
    await userEvent.setup().click(screen.getByRole('button', { name: 'Remover' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Remover Sodium?' });
    expect(
      await within(dialog).findByText('Nenhum outro item do pack depende disso.'),
    ).toBeDefined();
  });
});
