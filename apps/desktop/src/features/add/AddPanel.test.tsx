/**
 * Página Adicionar (SPEC T08; esboço `design/bug-01/adicionar.html`, opção 4) no app inteiro,
 * com o backend simulado: tela cheia com o menu do pack aberto, busca com "No pack" e sem versão
 * compatível, rolagem com a próxima página, seleção múltipla que abre **um** diálogo Adicionar
 * itens (CA-T08-11, lado da interface), aviso de fonte indisponível com "Tentar de novo" e erro
 * da busca.
 */
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { AddResult, SearchCursor, SearchPage, SearchResult } from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { deferred, ipcError, type Handler, type MockBackend } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { renderApp } from '../../test/render';
import { makeInventory, SODIUM as SODIUM_ITEM } from '../pack-editor/editor.fixtures';
import { editorBackend } from '../pack-editor/testing';
import {
  APPLESKIN,
  CATEGORIES,
  LITHIUM,
  makeHome,
  makeNode,
  makePage,
  makePlan,
  makePreview,
  makeResult,
  makeVersions,
  MODMENU,
  OLD_MOD,
  ref,
  SODIUM,
} from './add.fixtures';

const IRIS = makeResult({
  title: 'Iris',
  author: 'coderbot',
  summary: 'Shaders modernos.',
  sources: [ref('YL57xq9U', { slug: 'iris' })],
});

const PACK = { minecraft: '1.21.1', loader: 'fabric', loaderVersion: '0.16.5' };

function setup(handlers: Record<string, Handler> = {}) {
  return editorBackend({
    pack: PACK,
    inventory: makeInventory([SODIUM_ITEM]),
    handlers: {
      search_projects: () => makePage([SODIUM, MODMENU, APPLESKIN, IRIS, LITHIUM, OLD_MOD]),
      project_details: () => makePreview({ title: 'Mod Menu', projectId: 'mOgUt4GM' }),
      project_versions: () => makeVersions(),
      discover_home: () => makeHome(),
      kits_list: () => [],
      discover_categories: () => CATEGORIES,
      ...handlers,
    },
  });
}

/** Abre a página (sem texto o início da descoberta aparece). */
async function openAdd(url: string) {
  renderApp(`${url}/adicionar`);
  return screen.findByRole('heading', { level: 1, name: 'Adicionar ao pack' }, { timeout: 10_000 });
}

/**
 * Abre a página e digita `query` no campo. A busca só sai 300 ms depois da última tecla, e a
 * lista é redesenhada quando ela chega: espera o pedido com o texto inteiro antes de clicar.
 */
async function openAndSearch(app: { url: string; backend: MockBackend }, query: string) {
  await openAdd(app.url);
  await userEvent.type(
    screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
    query,
  );
  await waitFor(
    () => {
      expect(app.backend.callsOf('search_projects').at(-1)?.args.request).toMatchObject({
        query,
      });
    },
    { timeout: 5000 },
  );
}

/** O grupo dos resultados da busca ("Resultados para “mod”"). */
function results() {
  return screen.findByRole('rowgroup', { name: /^Resultados/ }, { timeout: 5000 });
}

/** O cursor da página que começa em `offset`. */
function cursorAt(offset: number): SearchCursor {
  return { offsets: [{ source: 'modrinth', offset, done: false }] };
}

/** O cursor pedido por uma chamada de `search_projects`. */
function cursorOf(args: Record<string, unknown> | undefined): SearchCursor | null {
  return (args?.request as { cursor?: SearchCursor | null } | undefined)?.cursor ?? null;
}

/** Sem internet: a busca responde com o erro da fonte. */
function searchDown(): never {
  return ipcError(
    makeAppError(
      { domain: 'project', code: 'SEARCH_SOURCE_UNAVAILABLE' },
      { params: { source: 'Modrinth' }, retryable: true },
    ),
  );
}

/** O aviso de que os mods do pack mudaram: a busca é relida. */
function inventoryChange(url: string) {
  return { packId: url.split('/').at(-1), areas: ['inventory'], external: true };
}

/** Deixa as respostas simuladas e os avisos do TanStack Query terminarem. */
async function settle() {
  for (let turn = 0; turn < 10; turn += 1) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
}

describe('página Adicionar', () => {
  it('abre pelo botão Adicionar de Mods, em tela cheia com o menu do pack aberto; axe', async () => {
    const { url } = setup();
    renderApp(`${url}/mods`);
    // A lista pronta (o cabeçalho da seção é remontado quando o inventário chega).
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    await userEvent.click(screen.getByRole('link', { name: 'Adicionar' }));
    expect(
      await screen.findByRole(
        'heading',
        { level: 1, name: 'Adicionar ao pack' },
        { timeout: 10_000 },
      ),
    ).toBeDefined();
    // O menu continua com os nomes e marca a Loja de mods, e não a seção Mods, como a atual.
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    for (const name of ['Mods', 'Loja de mods', 'Configs', 'Exportar']) {
      expect(within(menu).getByText(name).className).toBe('secmenu__name');
    }
    expect(within(menu).getByRole('link', { current: 'page' }).textContent).toBe('Loja de mods');
    expect(screen.getByRole('link', { name: 'Voltar para Mods' })).toBeDefined();
    expect(document.querySelector('.lockline')?.textContent).toContain(
      'Só versões para Minecraft 1.21.1 com Fabric',
    );
    expect(screen.getByRole('radiogroup', { name: 'Tipo' })).toBeDefined();
    expect(screen.getByRole('radio', { name: 'Mods' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('radio', { name: 'Lista' }).getAttribute('aria-checked')).toBe('true');
    // Escolher arquivo (P1-11): disponível; o fluxo está em `local/local.test.tsx`.
    expect(
      screen
        .getByRole('button', { name: 'Escolher arquivo do computador…' })
        .getAttribute('aria-disabled'),
    ).toBeNull();
    // Campo vazio e sem filtros: o início da descoberta, não a busca.
    expect(await screen.findByRole('rowgroup', { name: 'Populares' })).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('busca: Já no pack sem caixa, sem versão desabilitado; próxima página pelo cursor', async () => {
    const next = { offsets: [{ source: 'modrinth' as const, offset: 20, done: false }] };
    const second = makePage([makeResult({ title: 'Continuum', sources: [ref('CONT1234')] })]);
    const { url, backend } = setup({
      search_projects: (args) => {
        const request = args.request as { cursor?: unknown };
        return request.cursor
          ? second
          : makePage([SODIUM, MODMENU, LITHIUM, OLD_MOD], { next, total: 21 });
      },
    });
    await openAdd(url);
    await userEvent.type(
      screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
      'sodium',
    );
    expect(await screen.findByText('21 resultados para “sodium”, do Modrinth')).toBeDefined();
    const list = await results();
    const last = backend.callsOf('search_projects').at(-1);
    expect(last?.args.request).toEqual({
      query: 'sodium',
      kind: 'mod',
      sort: 'relevance',
      source: 'all',
      environment: null,
      includeIncompatible: false,
      category: null,
      cursor: null,
    });
    // Sodium está no inventário; Lithium vem marcado pela busca.
    const rowOf = (name: string) => {
      const row = within(list).getByRole('button', { name }).closest<HTMLElement>('[role="row"]');
      if (!row) throw new Error(`sem linha para ${name}`);
      return row;
    };
    expect(within(rowOf('Sodium')).queryByRole('checkbox')).toBeNull();
    expect(within(rowOf('Sodium')).getByText('No pack')).toBeDefined();
    expect(within(rowOf('Lithium')).queryByRole('checkbox')).toBeNull();
    expect(within(rowOf('Mod Antigo')).getByRole<HTMLInputElement>('checkbox').disabled).toBe(true);
    expect(within(rowOf('Mod Antigo')).getByText('Sem versão')).toBeDefined();
    expect(within(rowOf('Mod Menu')).getByText('Prospector')).toBeDefined();

    await userEvent.click(screen.getByRole('button', { name: 'Carregar mais' }));
    expect(await within(list).findByRole('button', { name: 'Continuum' })).toBeDefined();
    expect(backend.callsOf('search_projects').at(-1)?.args.request).toMatchObject({ cursor: next });
  });

  it('digitar a partir do início não busca com o texto anterior: um pedido só, com o texto inteiro', async () => {
    const { url, backend } = setup();
    await openAdd(url);
    expect(await screen.findByRole('rowgroup', { name: 'Populares' })).toBeDefined();
    const field = screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' });
    await userEvent.type(field, 's');
    // A primeira tecla já tira o início da tela, mas ainda não é uma busca.
    expect(screen.queryByRole('rowgroup', { name: 'Populares' })).toBeNull();
    await userEvent.type(field, 'odium');
    expect(await screen.findByText('6 resultados para “sodium”, do Modrinth')).toBeDefined();
    const queries = backend
      .callsOf('search_projects')
      .map((call) => (call.args.request as { query: string }).query);
    // Nenhuma busca com o campo vazio (o texto de antes da primeira tecla); a última é o texto
    // inteiro. Uma pausa no meio da digitação pode gerar uma busca com um pedaço, nunca vazia.
    expect(queries).not.toContain('');
    expect(queries.at(-1)).toBe('sodium');
  });

  it('CA-T08-11: marcar 3 e "Adicionar 3 ao pack" abre um único diálogo com os 3 e as dependências', async () => {
    const plan = makePlan({
      nodes: [
        ...makePlan().nodes.slice(0, 2),
        makeNode({ projectId: 'YL57xq9U', slug: 'iris', title: 'Iris', versionId: 'V-IRIS' }),
        ...makePlan().nodes.slice(2),
      ],
    });
    const added: AddResult = {
      added: plan.nodes.map((node) => ({
        key: node.key,
        title: node.title,
        path: `mods/${node.slug}.pw.toml`,
      })),
      skipped: [],
      removed: [],
    };
    const { url, backend } = setup({ add_plan: () => plan, add_apply: () => added });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    for (const name of ['Mod Menu', 'AppleSkin', 'Iris']) {
      await userEvent.click(
        within(list).getByRole('checkbox', { name: `Marcar ${name} para adicionar` }),
      );
    }
    const bar = screen.getByRole('region', { name: 'Itens marcados' });
    expect(bar.textContent).toContain('3 marcados · Mod Menu, AppleSkin e Iris');
    await userEvent.click(within(bar).getByRole('button', { name: 'Adicionar 3 ao pack' }));

    // O título faz a mesma conta do botão e do rodapé: 3 escolhidos + 2 obrigatórias.
    const dialog = await screen.findByRole('dialog', { name: 'Adicionar 5 itens ao pack' });
    expect(screen.getAllByRole('dialog')).toHaveLength(1);
    const tree = within(dialog).getByRole('table', { name: 'O que entra, por mod escolhido' });
    expect(within(tree).getByRole('button', { name: 'Fabric API' })).toBeDefined();
    expect(dialog.textContent).toContain('3 escolhidos + 2 obrigatórias = 5 itens');
    // O diálogo pede o plano dos 3 (a barra pode ter pedido antes, para as obrigatórias).
    expect(backend.callsOf('add_plan').at(-1)?.args.request).toEqual({
      items: [
        { source: 'modrinth', projectId: 'mOgUt4GM', versionId: null },
        { source: 'modrinth', projectId: 'EsAfCjCV', versionId: null },
        { source: 'modrinth', projectId: 'YL57xq9U', versionId: null },
      ],
    });
    await userEvent.click(within(dialog).getByRole('button', { name: 'Adicionar 5 itens' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(backend.callsOf('add_apply')).toHaveLength(1);
    expect(
      await screen.findByRole('link', { name: 'Voltar para Mods · 5 adicionados' }),
    ).toBeDefined();
    expect(screen.queryByRole('region', { name: 'Itens marcados' })).toBeNull();
  });

  it('o diálogo fecha quando a gravação termina, sem esperar a busca ser refeita', async () => {
    const page = makePage([MODMENU, APPLESKIN]);
    // Depois da gravação, a internet não responde: a busca refeita só chega quando o teste manda.
    const slow = deferred<SearchPage>();
    let saved = false;
    let rereads = 0;
    const { url, backend } = setup({
      search_projects: () => {
        if (!saved) return page;
        rereads += 1;
        return slow.promise;
      },
      add_plan: () => makePlan({ nodes: [makeNode()] }),
      add_apply: (): AddResult => {
        saved = true;
        return {
          added: [{ key: 'modrinth:mOgUt4GM', title: 'Mod Menu', path: 'mods/modmenu.pw.toml' }],
          skipped: [],
          removed: [],
        };
      },
    });
    await openAndSearch({ url, backend }, 'mod');
    await userEvent.click(
      within(await results()).getByRole('checkbox', { name: 'Marcar Mod Menu para adicionar' }),
    );
    await userEvent.click(screen.getByRole('button', { name: 'Adicionar 1 ao pack' }));
    const dialog = await screen.findByRole('dialog');
    await userEvent.click(await within(dialog).findByRole('button', { name: 'Adicionar 1 item' }));

    await waitFor(() => {
      expect(rereads).toBeGreaterThan(0);
    });
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(
      await screen.findByRole('link', { name: 'Voltar para Mods · 1 adicionado' }),
    ).toBeDefined();
    slow.resolve(page);
  });

  it('pré-visualização: clicar no nome mostra a descrição; Adicionar ao pack abre o diálogo do item', async () => {
    const { url, backend } = setup({
      add_plan: () => makePlan({ nodes: [makeNode()] }),
    });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    await userEvent.click(within(list).getByRole('button', { name: 'Mod Menu' }));
    const preview = await screen.findByRole('complementary', {
      name: 'Pré-visualização: Mod Menu',
    });
    expect(await within(preview).findByText('mais leve')).toBeDefined();
    await userEvent.click(within(preview).getByRole('button', { name: 'Adicionar ao pack' }));
    expect(
      await screen.findByRole('dialog', { name: /^Adicionar (Mod Menu|1 item ao pack)$/ }),
    ).toBeDefined();
    expect(backend.callsOf('add_plan')[0]?.args.request).toEqual({
      items: [{ source: 'modrinth', projectId: 'mOgUt4GM', versionId: 'SMxNOGZ6' }],
    });
  });

  it('adicionar pelo detalhe tira dos marcados só o que entrou', async () => {
    const { url, backend } = setup({
      add_plan: () => makePlan({ nodes: [makeNode()] }),
      add_apply: (): AddResult => ({
        added: [{ key: 'modrinth:mOgUt4GM', title: 'Mod Menu', path: 'mods/modmenu.pw.toml' }],
        skipped: [],
        removed: [],
      }),
    });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    for (const name of ['Mod Menu', 'AppleSkin']) {
      await userEvent.click(
        within(list).getByRole('checkbox', { name: `Marcar ${name} para adicionar` }),
      );
    }
    await userEvent.click(within(list).getByRole('button', { name: 'Mod Menu' }));
    const preview = await screen.findByRole('complementary', {
      name: 'Pré-visualização: Mod Menu',
    });
    await userEvent.click(
      await within(preview).findByRole('button', { name: 'Adicionar ao pack' }),
    );
    const dialog = await screen.findByRole('dialog');
    await userEvent.click(await within(dialog).findByRole('button', { name: 'Adicionar 1 item' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(
      await screen.findByRole('link', { name: 'Voltar para Mods · 1 adicionado' }),
    ).toBeDefined();
    const bar = screen.getByRole('region', { name: 'Itens marcados' });
    expect(bar.textContent).toContain('1 marcado · AppleSkin');
  });

  it('um marcado que entrou no pack por outro caminho sai da barra', async () => {
    let inventory = makeInventory([SODIUM_ITEM]);
    const { url, backend, row } = setup({
      inventory_list: () => inventory,
      add_plan: () => makePlan({ nodes: [makeNode()] }),
    });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    for (const name of ['Mod Menu', 'AppleSkin']) {
      await userEvent.click(
        within(list).getByRole('checkbox', { name: `Marcar ${name} para adicionar` }),
      );
    }
    const bar = screen.getByRole('region', { name: 'Itens marcados' });
    expect(bar.textContent).toContain('2 marcados · Mod Menu e AppleSkin');
    inventory = makeInventory([
      SODIUM_ITEM,
      { ...SODIUM_ITEM, key: 'modrinth:mOgUt4GM', name: 'Mod Menu', path: 'mods/modmenu.pw.toml' },
    ]);
    await act(() =>
      backend.emit('pack-changed', { packId: row.id, areas: ['inventory'], external: false }),
    );
    await waitFor(() => {
      expect(bar.textContent).toContain('1 marcado · AppleSkin');
    });
  });

  it('uma fonte fora do ar: aviso com "Tentar de novo", que refaz a busca', async () => {
    const page: SearchPage = makePage([MODMENU], {
      warnings: [{ source: 'curseforge', reason: 'unavailable', detail: 'erro 500' }],
    });
    const { url, backend } = setup({ search_projects: () => page });
    await openAndSearch({ url, backend }, 'mod');
    await results();
    expect(screen.getByText('Não foi possível buscar no CurseForge agora.')).toBeDefined();
    const before = backend.callsOf('search_projects').length;
    await userEvent.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    await waitFor(() => {
      expect(backend.callsOf('search_projects').length).toBeGreaterThan(before);
    });
  });

  it('busca com erro: painel com o motivo e "Tentar de novo"', async () => {
    const { url, backend } = setup({
      search_projects: () =>
        ipcError(
          makeAppError(
            { domain: 'project', code: 'SEARCH_SOURCE_UNAVAILABLE' },
            { params: { source: 'Modrinth' }, retryable: true },
          ),
        ),
    });
    await openAndSearch({ url, backend }, 'mod');
    expect(
      await screen.findByText(
        'Não foi possível falar com o Modrinth agora. Confira a internet e tente de novo.',
        {},
        { timeout: 5000 },
      ),
    ).toBeDefined();
    expect(screen.getByText('Não foi possível buscar agora.')).toBeDefined();
  });

  it('nada encontrado: oferece mostrar também os sem versão compatível', async () => {
    const { url, backend } = setup({ search_projects: () => makePage([]) });
    await openAndSearch({ url, backend }, 'xyz');
    expect(await screen.findByText('Nada encontrado para “xyz”')).toBeDefined();
    await userEvent.click(
      screen.getByRole('button', { name: 'Mostrar também os sem versão compatível' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('search_projects').at(-1)?.args.request).toMatchObject({
        includeIncompatible: true,
      });
    });
  });

  it('falha na próxima página: a lista fica, com o erro no fim; "Tentar de novo" pede só ela', async () => {
    const next = cursorAt(20);
    let offline = true;
    const { url, backend } = setup({
      search_projects: (args) => {
        if (!cursorOf(args)) return makePage([MODMENU, APPLESKIN], { next });
        return offline ? searchDown() : makePage([IRIS]);
      },
    });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    await userEvent.click(screen.getByRole('button', { name: 'Carregar mais' }));
    expect(await screen.findByText('Não foi possível carregar mais itens.')).toBeDefined();
    expect(within(list).getByRole('button', { name: 'Mod Menu' }).isConnected).toBe(true);
    expect(within(list).getByRole('button', { name: 'AppleSkin' }).isConnected).toBe(true);
    // Sem a sentinela, a rolagem não repete sozinha o pedido que falhou.
    expect(screen.queryByRole('button', { name: 'Carregar mais' })).toBeNull();

    offline = false;
    const before = backend.callsOf('search_projects').length;
    await userEvent.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    expect(await within(list).findByRole('button', { name: 'Iris' })).toBeDefined();
    const retried = backend.callsOf('search_projects').slice(before);
    expect(retried.map((call) => cursorOf(call.args))).toEqual([next]);
    expect(screen.queryByText('Não foi possível carregar mais itens.')).toBeNull();
  });

  it('releitura com erro: a lista fica, com o erro no fim, e "Tentar de novo" refaz a busca', async () => {
    let offline = false;
    const { url, backend } = setup({
      search_projects: () => (offline ? searchDown() : makePage([MODMENU], { next: cursorAt(20) })),
    });
    await openAndSearch({ url, backend }, 'mod');
    const list = await results();
    offline = true;
    await backend.emit('pack-changed', inventoryChange(url));
    expect(await screen.findByText('Não foi possível buscar agora.')).toBeDefined();
    expect(within(list).getByRole('button', { name: 'Mod Menu' }).isConnected).toBe(true);

    offline = false;
    await userEvent.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    expect(await screen.findByRole('button', { name: 'Carregar mais' })).toBeDefined();
    expect(screen.queryByText('Não foi possível buscar agora.')).toBeNull();
    expect(cursorOf(backend.callsOf('search_projects').at(-1)?.args)).toBeNull();
  });

  it('releitura com erro sem nenhum resultado: continua dizendo que nada foi encontrado, com o erro', async () => {
    let offline = false;
    const { url, backend } = setup({
      search_projects: () => (offline ? searchDown() : makePage([])),
    });
    await openAndSearch({ url, backend }, 'xyz');
    expect(await screen.findByText('Nada encontrado para “xyz”')).toBeDefined();
    offline = true;
    await backend.emit('pack-changed', inventoryChange(url));
    expect(await screen.findByText('Não foi possível buscar agora.')).toBeDefined();
    expect(screen.getByText('Nada encontrado para “xyz”')).toBeDefined();
  });
});

describe('rolagem infinita', () => {
  /** A raiz e a margem de cada observador criado. */
  let roots: { root: Element | Document | null | undefined; margin: string | undefined }[] = [];

  /** Um fim de lista sempre à vista: observar avisa na hora, como o primeiro aviso do navegador. */
  function sentinelAlwaysInView() {
    roots = [];
    class FakeObserver {
      private live = true;
      constructor(
        private readonly notify: IntersectionObserverCallback,
        options?: IntersectionObserverInit,
      ) {
        roots.push({ root: options?.root, margin: options?.rootMargin });
      }
      observe() {
        queueMicrotask(() => {
          if (!this.live) return;
          act(() => {
            this.notify(
              [{ isIntersecting: true } as IntersectionObserverEntry],
              this as unknown as IntersectionObserver,
            );
          });
        });
      }
      disconnect() {
        this.live = false;
      }
    }
    vi.stubGlobal('IntersectionObserver', FakeObserver);
  }

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  /** Uma busca de páginas numeradas: `itemsOf(1)` é a primeira. */
  function pagedSearch(itemsOf: (page: number) => SearchResult[], last = 100) {
    return (args: Record<string, unknown>) => {
      const page = (cursorOf(args)?.offsets[0]?.offset ?? 0) / 20 + 1;
      return makePage(itemsOf(page), { next: page < last ? cursorAt(page * 20) : null });
    };
  }

  function numbered(page: number, overrides: Partial<SearchResult> = {}): SearchResult {
    return makeResult({
      title: `Mod ${String(page)}`,
      sources: [ref(`PAGE${String(page)}`)],
      ...overrides,
    });
  }

  it('antecipa pela área que rola e continua quando a página nova só traz itens escondidos', async () => {
    const { url, backend } = setup({
      search_projects: pagedSearch((page) => [numbered(page, { inPack: page < 3 })], 3),
    });
    await openAdd(url);
    await userEvent.click(await screen.findByRole('checkbox', { name: 'O que já está no pack' }));
    sentinelAlwaysInView();
    await userEvent.type(
      screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
      'mod',
    );
    expect(await screen.findByRole('button', { name: 'Mod 3' })).toBeDefined();
    expect(backend.callsOf('search_projects')).toHaveLength(3);
    const scroller = document.querySelector('.addscroll');
    expect(scroller).not.toBeNull();
    expect(roots.every(({ root }) => root === scroller)).toBe(true);
    expect(roots[0]?.margin).toBe('600px 0px');
  });

  it('para depois de 5 páginas sozinhas sem item visível novo; "Carregar mais" recomeça', async () => {
    const { url, backend } = setup({
      search_projects: pagedSearch((page) => [numbered(page, { inPack: page > 1 })]),
    });
    await openAdd(url);
    await userEvent.click(await screen.findByRole('checkbox', { name: 'O que já está no pack' }));
    sentinelAlwaysInView();
    await userEvent.type(
      screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
      'mod',
    );
    // A primeira página e as 5 pedidas sozinhas; depois, só o botão.
    await waitFor(() => {
      expect(screen.queryByText('Rolar carrega mais 20.')).toBeNull();
      expect(backend.callsOf('search_projects')).toHaveLength(6);
    });
    const more = await screen.findByRole('button', { name: 'Carregar mais' });
    await settle();
    expect(backend.callsOf('search_projects')).toHaveLength(6);

    await userEvent.click(more);
    // A do clique e mais 5 sozinhas.
    await waitFor(() => {
      expect(backend.callsOf('search_projects')).toHaveLength(12);
    });
    await screen.findByRole('button', { name: 'Carregar mais' });
    await settle();
    expect(backend.callsOf('search_projects')).toHaveLength(12);
  });

  it('a falha de uma página pedida pela rolagem não é repetida sozinha', async () => {
    const { url, backend } = setup({
      search_projects: (args) =>
        cursorOf(args) ? searchDown() : makePage([MODMENU], { next: cursorAt(20) }),
    });
    await openAdd(url);
    sentinelAlwaysInView();
    await userEvent.type(
      screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
      'mod',
    );
    expect(await screen.findByText('Não foi possível carregar mais itens.')).toBeDefined();
    await settle();
    expect(screen.getByRole('button', { name: 'Mod Menu' })).toBeDefined();
    expect(backend.callsOf('search_projects')).toHaveLength(2);
  });
});

describe('"Loja de mods" no menu com a loja já aberta em outro tipo', () => {
  const PACK_ICONS = makeResult({
    title: 'Fresh Icons',
    author: 'artista',
    summary: 'Ícones novos.',
    sources: [ref('RPicons1', { slug: 'fresh-icons' })],
  });

  /** Cada tipo com as suas categorias; categoria de outro tipo é recusada, como no backend. */
  function setupKinds(handlers: Record<string, Handler> = {}) {
    return setup({
      discover_categories: (args) =>
        args.kind === 'resourcePack'
          ? [{ id: 'rp-combate', name: 'Combate', sources: ['modrinth', 'curseforge'] }]
          : CATEGORIES,
      search_projects: (args) => {
        const { kind, category } = args.request as { kind: string; category: string | null };
        if (kind !== 'resourcePack' && category === 'rp-combate') {
          return ipcError(makeAppError({ domain: 'project', code: 'INVALID_INPUT' }));
        }
        return makePage([PACK_ICONS]);
      },
      ...handlers,
    });
  }

  async function openKind(url: string, tipo: string) {
    renderApp(`${url}/adicionar?tipo=${tipo}`);
    await screen.findByRole(
      'heading',
      { level: 1, name: 'Adicionar ao pack' },
      { timeout: 10_000 },
    );
  }

  async function clickStore() {
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    await userEvent.click(within(menu).getByRole('link', { name: 'Loja de mods' }));
    await waitFor(() => {
      expect(screen.getByRole('radio', { name: 'Mods' }).getAttribute('aria-checked')).toBe('true');
    });
    await settle();
  }

  it('sem a categoria e os marcados do tipo anterior: volta ao início, sem erro', async () => {
    const { url, backend } = setupKinds();
    await openKind(url, 'resourcePack');
    await userEvent.click(await screen.findByRole('button', { name: 'Combate' }));
    await userEvent.click(
      await screen.findByRole('checkbox', { name: 'Marcar Fresh Icons para adicionar' }),
    );
    expect(screen.getByRole('region', { name: 'Itens marcados' })).toBeDefined();
    await clickStore();
    expect(await screen.findByRole('rowgroup', { name: 'Populares' })).toBeDefined();
    expect(screen.queryByRole('region', { name: 'Itens marcados' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Todas' }).getAttribute('aria-pressed')).toBe('true');
    // Nem um pedido passageiro com a categoria do outro tipo.
    expect(
      backend
        .callsOf('search_projects')
        .every((call) => (call.args.request as { kind: string }).kind === 'resourcePack'),
    ).toBe(true);
  });

  it('com um modpack aberto: ele fecha, sem virar o detalhe de um mod', async () => {
    const { url, backend } = setupKinds();
    await openKind(url, 'modpack');
    await userEvent.click(
      await screen.findByRole('button', { name: 'Ver os mods de Fresh Icons' }),
    );
    expect(screen.queryByRole('complementary', { name: 'Filtros' })).toBeNull();
    await clickStore();
    expect(screen.getByRole('complementary', { name: 'Filtros' })).toBeDefined();
    expect(screen.queryByRole('region', { name: 'Detalhes do mod' })).toBeNull();
    expect(backend.callsOf('project_details')).toHaveLength(0);
  });

  it('com arquivos do computador abertos: a lista fecha e o início aparece', async () => {
    const { url, backend } = setupKinds({
      add_local_inspect: () => [],
      add_local_discard: () => null,
    });
    await openKind(url, 'shader');
    await act(() =>
      backend.emit('local-files-dropped', {
        files: [{ token: 'D1', fileName: 'luz.zip' }],
        ignored: 0,
      }),
    );
    await screen.findByRole('button', { name: 'Voltar para a busca' });
    await clickStore();
    expect(screen.queryByRole('button', { name: 'Voltar para a busca' })).toBeNull();
    expect(await screen.findByRole('rowgroup', { name: 'Populares' })).toBeDefined();
  });

  it('o link colado de outro tipo mantém o detalhe aberto; a Loja de mods o fecha', async () => {
    const { url } = setupKinds({
      add_link_modrinth: () => ({
        projectId: 'R6NEzAwj',
        title: 'Complementary',
        kind: 'shader',
        versionId: null,
      }),
    });
    await openAdd(url);
    const field = screen.getByRole<HTMLInputElement>('searchbox', {
      name: 'Buscar pelo nome ou colar um link',
    });
    const link = 'https://modrinth.com/shader/complementary-reimagined';
    await userEvent.click(field);
    await userEvent.paste(link);
    await waitFor(
      () => {
        expect(screen.getByRole('radio', { name: 'Shaders' }).getAttribute('aria-checked')).toBe(
          'true',
        );
      },
      { timeout: 5000 },
    );
    await settle();
    expect(screen.getByRole('complementary', { name: /^Pré-visualização/ })).toBeDefined();
    await clickStore();
    expect(screen.queryByRole('complementary', { name: /^Pré-visualização/ })).toBeNull();
    // O texto do campo fica, como ao trocar o tipo pelo seletor.
    expect(field.value).toBe(link);
  });
});
