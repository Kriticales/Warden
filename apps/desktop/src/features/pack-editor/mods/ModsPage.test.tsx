/**
 * Lista de Mods (SPEC T06; CA-T06-05): o que é redesenhado a cada clique e as linhas dos grupos
 * virtualizados quando algo acima deles muda de altura; e a espera pela conferência do aviso das
 * configs pessoais (CA-T12-15). No app inteiro, com o backend simulado.
 */
import { act, render, screen, waitFor, within } from '@testing-library/react';
import { createMemoryHistory } from '@tanstack/react-router';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { App, createQueryClient } from '../../../app/App';
import { MAIN_ID } from '../../../app/layout/focus';
import type * as PixelArt from '../../../components/common/PixelArt';
import { queryKeys } from '../../../lib/ipc/keys';
import { deferred, ipcError, type Deferred } from '../../../test/backend';
import { makeAppError } from '../../../test/factories';
import { renderApp } from '../../../test/render';
import { makeHistory } from '../../versioning/versioning.fixtures';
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

describe('CA-T12-15 (acab-68): Mods espera a conferência do aviso do options.txt', () => {
  const BANNER = 'O options.txt agora fica só neste computador';
  const banner = () => screen.queryByRole('region', { name: BANNER });
  const search = () => screen.queryByRole('searchbox', { name: 'Buscar no pack' });
  const loading = () => screen.queryByText('Lendo o índice do pack…');
  const menu = () => screen.findByRole('navigation', { name: 'Seções do pack' });

  /** Um pack com a conferência na mão do teste; `answer` troca a resposta das próximas leituras. */
  function packWithCheck(first: Promise<string[]> | string[], id?: string) {
    let answer = first;
    const setup = editorBackend({
      ...(id ? { pack: { id } } : {}),
      handlers: {
        config_personal_in_pack: () => answer,
        history_get: () => makeHistory({ lastVersion: '1.4.2' }),
      },
    });
    return {
      ...setup,
      answer: (next: Promise<string[]> | string[]) => {
        answer = next;
      },
    };
  }

  /** Abre Mods com a conferência presa e espera a lista já ter chegado (o contador do menu). */
  async function openWaiting(): Promise<Deferred<string[]>> {
    const check = deferred<string[]>();
    renderApp(packWithCheck(check.promise).url);
    await within(await menu()).findByLabelText('4 itens');
    return check;
  }

  it('sem resposta, só o carregamento; com ela, a lista e o aviso surgem juntos', async () => {
    const check = await openWaiting();
    expect(search()).toBeNull();
    expect(screen.queryByRole('heading', { level: 1, name: 'Mods' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Adicionar' })).toBeNull();
    expect(loading()?.closest('[role="status"]')).not.toBeNull();
    expect(banner()).toBeNull();

    check.resolve(['options.txt']);
    await screen.findByRole('link', { name: 'Adicionar' });
    // Na mesma hora, sem esperar de novo: nada chega depois para empurrar os botões.
    expect(banner()).not.toBeNull();
    expect(search()).not.toBeNull();
    expect(loading()).toBeNull();
  });

  it('sem config pessoal no pack, a lista aparece sem o aviso', async () => {
    const check = await openWaiting();
    check.resolve([]);
    await screen.findByRole('searchbox', { name: 'Buscar no pack' });
    expect(banner()).toBeNull();
  });

  it('se a conferência falha, a lista aparece sem o aviso e não some quando ela é refeita', async () => {
    const check = deferred<string[]>();
    const { backend, row, url, answer } = packWithCheck(check.promise);
    renderApp(url);
    await within(await menu()).findByLabelText('4 itens');
    check.fail(makeAppError({ domain: 'app', code: 'INTERNAL' }));
    await screen.findByRole('searchbox', { name: 'Buscar no pack' });
    expect(banner()).toBeNull();

    const asked = () => backend.callsOf('config_personal_in_pack').length;
    const before = asked();
    answer(deferred<string[]>().promise);
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['configs'], external: true }),
    );
    await waitFor(() => {
      expect(asked()).toBeGreaterThan(before);
    });
    expect(search()).not.toBeNull();
    expect(loading()).toBeNull();
  });

  it('ao voltar para Mods com a resposta já lida, a lista aparece sem carregar de novo', async () => {
    const user = userEvent.setup();
    const { url, answer } = packWithCheck([]);
    await openMods(url);
    await user.click(within(await menu()).getByRole('link', { name: /Histórico/ }));
    await screen.findByRole('heading', { level: 1, name: 'Histórico' });

    answer(deferred<string[]>().promise);
    await user.click(within(await menu()).getByRole('link', { name: /Mods/ }));
    await screen.findByRole('searchbox', { name: 'Buscar no pack' });
    expect(loading()).toBeNull();
  });

  it('depois de "Agora não", a lista não espera a conferência nem a repete', async () => {
    const user = userEvent.setup();
    // Pack próprio: "Agora não" vale até o app fechar.
    const { backend, url, answer } = packWithCheck(
      ['options.txt'],
      '3c5b7f04-2f0e-4d0b-8a57-51f3a0c9d268',
    );
    const { unmount } = renderApp(url);
    await user.click(await screen.findByRole('button', { name: 'Agora não' }, { timeout: 10_000 }));
    expect(banner()).toBeNull();
    expect(search()).not.toBeNull();
    unmount();

    const asked = backend.callsOf('config_personal_in_pack').length;
    answer(deferred<string[]>().promise);
    await openMods(url);
    expect(banner()).toBeNull();
    expect(backend.callsOf('config_personal_in_pack')).toHaveLength(asked);
  });
});

describe('T06: imagens dos mods da CurseForge', () => {
  const TOKEN = 'aHR0cHM6Ly9tZWRpYS5mb3JnZWNkbi5uZXQvYS5wbmc';
  const ICON = { projectId: '238222', iconUrl: `warden-img://localhost/${TOKEN}` };
  const curseforge = makeItem({ name: 'Do Forge', source: 'curseforge', projectId: '238222' });

  /** A imagem da linha do item; `null` enquanto a linha mostra só o desenho. */
  const rowImage = (name: string) =>
    screen
      .getByRole('checkbox', { name: `Selecionar ${name}` })
      .closest('tr')
      ?.querySelector<HTMLImageElement>('img.tile__image') ?? null;

  async function showsImage() {
    await waitFor(() => {
      expect(rowImage('Do Forge')?.getAttribute('src')).toContain(TOKEN);
    });
  }

  it('a linha ganha a imagem, pedida uma vez por projeto', async () => {
    const twin = makeItem({ name: 'Do Forge extra', source: 'curseforge', projectId: '238222' });
    const { backend, url } = editorBackend({
      inventory: makeInventory([curseforge, twin, makeItem({ name: 'Do Modrinth' })]),
      handlers: { curseforge_icons: () => [ICON] },
    });
    await openMods(url);
    await showsImage();
    expect(rowImage('Do Modrinth')).toBeNull();
    expect(backend.callsOf('curseforge_icons').map((call) => call.args)).toEqual([
      { projectIds: ['238222'] },
    ]);
  });

  it('a lista aparece antes da resposta', async () => {
    const answer = deferred<(typeof ICON)[]>();
    const { url } = editorBackend({
      inventory: makeInventory([curseforge]),
      handlers: { curseforge_icons: () => answer.promise },
    });
    await openMods(url);
    expect(rowImage('Do Forge')).toBeNull();
    answer.resolve([ICON]);
    await showsImage();
  });

  it('sem a resposta, fica o desenho e nada avisa', async () => {
    const { backend, url } = editorBackend({
      inventory: makeInventory([curseforge]),
      handlers: {
        curseforge_icons: () =>
          ipcError(makeAppError({ domain: 'curseforge', code: 'CURSEFORGE_KEY_INVALID' })),
      },
    });
    await openMods(url);
    await waitFor(() => {
      expect(backend.callsOf('curseforge_icons')).toHaveLength(1);
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(rowImage('Do Forge')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('sem mods da CurseForge, não há pedido', async () => {
    const { backend, url } = editorBackend({
      inventory: makeInventory([makeItem({ name: 'Do Modrinth', projectId: 'AANobbMI' })]),
    });
    await openMods(url);
    expect(backend.callsOf('curseforge_icons')).toHaveLength(0);
  });

  it('trocar a chave (que invalida o pack) pede as imagens de novo', async () => {
    let icons: (typeof ICON)[] = [];
    const { backend, url } = editorBackend({
      inventory: makeInventory([curseforge]),
      handlers: { curseforge_icons: () => icons },
    });
    const queryClient = createQueryClient();
    render(
      <App history={createMemoryHistory({ initialEntries: [url] })} queryClient={queryClient} />,
    );
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    await waitFor(() => {
      expect(backend.callsOf('curseforge_icons')).toHaveLength(1);
    });
    icons = [ICON];
    await act(() => queryClient.invalidateQueries({ queryKey: ['pack'] }));
    await showsImage();
  });

  it('um pedido que falhou é feito de novo com a lista aberta, cada vez mais espaçado', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      let online = false;
      const { backend, url } = editorBackend({
        inventory: makeInventory([curseforge]),
        handlers: {
          curseforge_icons: () =>
            online ? [ICON] : ipcError(makeAppError({ domain: 'curseforge', code: 'UNAVAILABLE' })),
        },
      });
      await openMods(url);
      await waitFor(() => {
        expect(backend.callsOf('curseforge_icons')).toHaveLength(1);
      });
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(backend.callsOf('curseforge_icons')).toHaveLength(2);
      online = true;
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(backend.callsOf('curseforge_icons')).toHaveLength(2);
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      await showsImage();
      // Com as imagens, não há mais pedidos.
      await act(() => vi.advanceTimersByTimeAsync(300_000));
      expect(backend.callsOf('curseforge_icons')).toHaveLength(3);
    } finally {
      vi.useRealTimers();
    }
  });

  it('a resposta vazia não fica valendo: reabrir a lista pede de novo', async () => {
    let icons: (typeof ICON)[] = [];
    const { backend, url } = editorBackend({
      inventory: makeInventory([curseforge]),
      handlers: { curseforge_icons: () => icons },
    });
    const queryClient = createQueryClient();
    const open = async () => {
      const view = render(
        <App history={createMemoryHistory({ initialEntries: [url] })} queryClient={queryClient} />,
      );
      await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
      return view;
    };
    const first = await open();
    await waitFor(() => {
      expect(backend.callsOf('curseforge_icons')).toHaveLength(1);
    });
    first.unmount();
    icons = [ICON];
    const second = await open();
    await showsImage();
    second.unmount();
    // Com as imagens, reabrir usa a resposta guardada.
    await open();
    await showsImage();
    expect(backend.callsOf('curseforge_icons')).toHaveLength(2);
  });

  /** A lista com dois mods da CurseForge; `icons` responde pelos IDs pedidos. */
  async function openTwo(icons: (ids: string[]) => (typeof ICON)[]) {
    const other = makeItem({ name: 'Do Forge 2', source: 'curseforge', projectId: '32274' });
    let inventory = makeInventory([curseforge, other]);
    const { url, row } = editorBackend({
      handlers: {
        inventory_list: () => inventory,
        curseforge_icons: (args) => icons(args.projectIds as string[]),
      },
    });
    const queryClient = createQueryClient();
    render(
      <App history={createMemoryHistory({ initialEntries: [url] })} queryClient={queryClient} />,
    );
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    await showsImage();
    return {
      queryClient,
      row,
      removeOther: async () => {
        inventory = makeInventory([curseforge]);
        const queryKey = queryKeys.packArea(row.id, 'inventory');
        await act(() => queryClient.invalidateQueries({ queryKey }));
      },
    };
  }

  it('se o pedido seguinte falha, as imagens que já chegaram ficam', async () => {
    const { queryClient, row, removeOther } = await openTwo((ids) =>
      ids.length === 2
        ? [ICON]
        : ipcError(makeAppError({ domain: 'curseforge', code: 'CURSEFORGE_KEY_INVALID' })),
    );
    await removeOther();
    const queryKey = [...queryKeys.pack(row.id), 'curseforgeIcons'];
    await waitFor(() => {
      const queries = queryClient.getQueryCache().findAll({ queryKey });
      expect(queries.map((query) => query.state.status)).toContain('error');
    });
    expect(screen.queryByRole('checkbox', { name: 'Selecionar Do Forge 2' })).toBeNull();
    expect(rowImage('Do Forge')?.getAttribute('src')).toContain(TOKEN);
  });

  it('a resposta vazia do pedido seguinte (sem chave) tira as imagens', async () => {
    const { removeOther } = await openTwo((ids) => (ids.length === 2 ? [ICON] : []));
    await removeOther();
    await waitFor(() => {
      expect(rowImage('Do Forge')).toBeNull();
    });
  });
});
