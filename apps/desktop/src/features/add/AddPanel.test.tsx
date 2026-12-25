/**
 * Página Adicionar (SPEC T08; esboço `design/bug-01/adicionar.html`, opção 4) no app inteiro,
 * com o backend simulado: tela cheia com o menu recolhido, busca com "No pack" e sem versão
 * compatível, rolagem com a próxima página, seleção múltipla que abre **um** diálogo Adicionar
 * itens (CA-T08-11, lado da interface), aviso de fonte indisponível com "Tentar de novo" e erro
 * da busca.
 */
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type { AddResult, SearchCursor, SearchPage } from '../../lib/ipc/bindings';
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

describe('página Adicionar', () => {
  it('abre pelo botão Adicionar de Mods, em tela cheia com o menu recolhido; axe', async () => {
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
    expect(document.querySelector('.secmenu--compact')).not.toBeNull();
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
