/**
 * Buscar em todas as configs (SPEC T12; C-05) na seção Configs, com o `config_search`
 * simulado:
 *
 * - CA-T12-06 (componente): a busca espera a última tecla, mostra "N resultados em M arquivos"
 *   agrupados por arquivo com os trechos destacados, e clicar abre o arquivo na linha da chave;
 * - no modo Formulário, clicar num resultado leva ao campo da chave (ui-configs-9);
 * - leitura em andamento, sem resultado, instância que não existe, erro, filtro "Só deste mod",
 *   resultados cortados, Esc e Limpar busca;
 * - dados sempre atuais (CA-T12-07): numa edição por fora, o `config-index-changed` relê a busca e
 *   o `pack-changed` do vigia do pack relê a árvore, o arquivo aberto e o cabeçalho;
 * - o editor com alterações não salvas continua montado enquanto os resultados aparecem.
 */
import { EditorView } from '@codemirror/view';
import { QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { createQueryClient } from '../../../app/App';
import type {
  ConfigForm,
  ConfigSearchGroup,
  ConfigSearchHit,
  ConfigSearchResponse,
  IndexStatus,
  MarkedText,
} from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { ipcError } from '../../../test/backend';
import { makeAppError } from '../../../test/factories';
import { renderApp } from '../../../test/render';
import { editorBackend, overviewFromTree } from '../../pack-editor/testing';
import { makeSettings } from '../../settings/testing';
import { setEditorMode } from '../form/model';
import { useConfigSearch } from './api';

const CREATE = 'config/create-common.toml';
const CREATE_TEXT = '# Create\n[worldgen]\n\t#Desliga perto do spawn\n\tdisableWorldGen = false\n';
const SUPP = 'config/supplementaries-common.toml';
const SUPP_TEXT = 'bird_spawn = true\nother = 1\njar_spawn_rate = 0.05\n';

const READY: IndexStatus = {
  available: true,
  ready: true,
  indexedFiles: 2,
  totalFiles: 2,
  entries: 7,
};

/** Texto com `marked` destacado onde aparece. */
function mark(text: string, marked = 'spawn'): MarkedText {
  const at = text.toLowerCase().indexOf(marked);
  if (at < 0) return { parts: [{ text, marked: false }] };
  return {
    parts: [
      { text: text.slice(0, at), marked: false },
      { text: text.slice(at, at + marked.length), marked: true },
      { text: text.slice(at + marked.length), marked: false },
    ].filter((part) => part.text !== ''),
  };
}

function hit(line: number, key: string, value: string, comment?: string): ConfigSearchHit {
  return {
    line,
    field: 'key',
    key: mark(key),
    label: null,
    value: { parts: [{ text: value, marked: false }] },
    comment: comment ? mark(comment) : null,
    text: null,
    changed: false,
  };
}

const GROUPS: ConfigSearchGroup[] = [
  {
    path: SUPP,
    modId: 'supplementaries',
    hits: [hit(1, 'bird_spawn', 'true'), hit(3, 'jar_spawn_rate', '0.05')],
    total: 2,
  },
  {
    path: CREATE,
    modId: 'create',
    hits: [hit(4, 'worldgen.disableWorldGen', 'false', 'Desliga perto do spawn')],
    total: 1,
  },
];

/** O formulário de um texto `chave = valor`, um campo por linha. */
function formOf(text: string): ConfigForm {
  return {
    availability: { kind: 'ready' },
    items: text.split('\n').flatMap((line, index) => {
      const [, key, value] = /^\s*(\w+) = (.*)$/.exec(line) ?? [];
      if (key === undefined || value === undefined) return [];
      return {
        kind: 'field' as const,
        path: [key],
        key,
        line: index + 1,
        value: { type: 'string' as const, value },
        control: { type: 'text' as const },
        confidence: 'high' as const,
        description: null,
        range: null,
        default: null,
        defaultState: 'unknown' as const,
        outOfRange: false,
        label: null,
      };
    }),
  };
}

interface Options {
  /** Resposta de `config_search` para cada busca (a vazia só prepara). */
  answer?: (args: Record<string, unknown>) => ConfigSearchResponse;
  instance?: boolean;
  /** Arquivos em que o teste local está diferente do pack. */
  differs?: string[];
}

function results(groups: ConfigSearchGroup[], extra: Partial<ConfigSearchResponse> = {}) {
  return {
    status: READY,
    results: {
      groups,
      totalHits: groups.reduce((sum, group) => sum + group.total, 0),
      totalFiles: groups.length,
      truncated: false,
      mods: [
        { id: 'create', hits: 1 },
        { id: 'supplementaries', hits: 2 },
      ],
    },
    cancelled: false,
    ...extra,
  } satisfies ConfigSearchResponse;
}

function defaultAnswer(args: Record<string, unknown>): ConfigSearchResponse {
  if (args.query === '') return { status: READY, results: null, cancelled: false };
  const groups =
    args.modId === 'create' ? GROUPS.filter((group) => group.modId === 'create') : GROUPS;
  return results(args.query === 'spawn' ? groups : []);
}

function openConfigs(path = '', options: Options = {}) {
  const disk: Record<string, string> = { [CREATE]: CREATE_TEXT, [SUPP]: SUPP_TEXT };
  const tree = (args: Record<string, unknown>) =>
    args.origin === 'instance' && !options.instance
      ? { available: false, files: [], truncated: false }
      : {
          available: true,
          files: Object.keys(disk).map((file) => ({
            path: file,
            size: 10,
            modifiedAtMs: 1,
            binary: false,
          })),
          truncated: false,
        };
  const { backend, url } = editorBackend({
    pack: { loader: 'forge', minecraft: '1.20.1' },
    handlers: {
      settings_get: () => makeSettings({ configDiffBeforeSave: true }),
      config_tree: tree,
      config_overview: async (args) => {
        const overview = await overviewFromTree(tree, args.packId);
        return {
          ...overview,
          files: overview.files.map((file) =>
            options.differs?.includes(file.path)
              ? { ...file, differs: true, differences: 1 }
              : file,
          ),
        };
      },
      config_read: (args) => {
        const text = disk[args.path as string] ?? '';
        return {
          path: args.path as string,
          text,
          hash: `h-${String(text.length)}`,
          size: text.length,
          lineEnding: 'lf',
          readOnly: null,
          modifiedAtMs: 1,
        };
      },
      config_form: (args) => formOf(args.text as string),
      config_search: (args) => (options.answer ?? defaultAnswer)(args),
    },
  });
  renderApp(`${url}/configs${path}`);
  return { backend, url, disk };
}

function searchBox() {
  return screen.findByRole('searchbox', { name: 'Buscar em todas as configs' });
}

function searches(backend: ReturnType<typeof openConfigs>['backend']) {
  return backend.callsOf('config_search').map((call) => call.args.query);
}

async function editorView(): Promise<EditorView> {
  const textbox = await screen.findByRole('textbox', { name: /^Conteúdo de / });
  const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
  if (!view) throw new Error('editor do CodeMirror não encontrado');
  return view;
}

describe('Buscar em todas as configs (C-05)', () => {
  it('CA-T12-06: espera a última tecla, agrupa por arquivo, destaca e abre na linha; axe', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs();
    await screen.findByRole('treeitem', { name: /create-common\.toml/ });
    // O índice é preparado ao abrir a seção, antes da primeira tecla.
    await waitFor(() => {
      expect(searches(backend)).toContain('');
    });

    await user.type(await searchBox(), 'spawn');
    const title = await screen.findByRole('heading', {
      level: 2,
      name: '3 resultados em 2 arquivos para “spawn”',
    });
    // Uma busca só, depois da última tecla (nada de "s", "sp"…).
    expect(searches(backend).filter((query) => query !== '')).toEqual(['spawn']);

    const panel = title.closest('section');
    if (!panel) throw new Error('painel de resultados não encontrado');
    const supp = within(panel).getByRole('region', { name: SUPP });
    const create = within(panel).getByRole('region', { name: CREATE });
    expect(within(supp).getAllByRole('button')).toHaveLength(2);
    expect(within(create).getByRole('button').textContent).toContain('Desliga perto do spawn');
    const marks = [...panel.querySelectorAll('mark')].map((node) => node.textContent);
    expect(marks).toEqual(['spawn', 'spawn', 'spawn']);
    expect(await axePage(document.body)).toHaveNoViolations();

    // Clicar abre o arquivo na linha da chave, com o foco no editor.
    await user.click(within(create).getByRole('button', { name: /disableWorldGen/ }));
    await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
    await screen.findByText(/linha 4, coluna 1/);
    const view = await editorView();
    await waitFor(() => {
      expect(view.hasFocus).toBe(true);
    });
    expect(view.state.doc.lineAt(view.state.selection.main.head).number).toBe(4);
    expect(screen.queryByRole('heading', { name: /resultados em/ })).toBeNull();

    // Voltar ao campo mostra os resultados de novo; outro resultado do mesmo arquivo também vai.
    await user.click(await searchBox());
    const again = await screen.findByRole('region', { name: SUPP });
    await user.click(within(again).getByRole('button', { name: /jar_spawn_rate/ }));
    await screen.findByText(/linha 3, coluna 1/);
  });

  it('dois resultados seguidos do mesmo arquivo: cada clique leva à linha dele', async () => {
    const user = userEvent.setup();
    openConfigs();
    await user.type(await searchBox(), 'spawn');
    await user.click(await screen.findByRole('button', { name: /bird_spawn/ }));
    await screen.findByText(/linha 1, coluna 1/);
    await user.click(await searchBox());
    await user.click(await screen.findByRole('button', { name: /jar_spawn_rate/ }));
    await screen.findByText(/linha 3, coluna 1/);
    // O mesmo resultado outra vez, com o cursor em outro lugar.
    const view = await editorView();
    act(() => {
      view.dispatch({ selection: { anchor: 0 } });
    });
    await screen.findByText(/linha 1, coluna 1/);
    await user.click(await searchBox());
    await user.click(await screen.findByRole('button', { name: /jar_spawn_rate/ }));
    await screen.findByText(/linha 3, coluna 1/);
  });

  describe('no modo Formulário', () => {
    const scrolled: Element[] = [];
    beforeEach(() => {
      scrolled.length = 0;
      setEditorMode('form');
      // O jsdom não tem `scrollIntoView`.
      Object.assign(Element.prototype, {
        scrollIntoView(this: Element) {
          scrolled.push(this);
        },
      });
    });
    afterEach(() => {
      Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
      setEditorMode('text');
    });

    async function openResult(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
      await user.click(await searchBox());
      await user.click(await screen.findByRole('button', { name }));
    }
    async function focusOn(name: string) {
      await waitFor(() => {
        expect(document.activeElement?.getAttribute('aria-label')).toBe(name);
      });
      expect(scrolled.at(-1)?.contains(document.activeElement)).toBe(true);
    }

    it('clicar num resultado leva ao campo da chave, uma vez por clique', async () => {
      const user = userEvent.setup();
      const { backend, url, disk } = openConfigs();
      await user.type(await searchBox(), 'spawn');
      await openResult(user, /disableWorldGen/);
      await focusOn('disableWorldGen');
      expect(screen.getByRole('radio', { name: 'Formulário' }).getAttribute('aria-checked')).toBe(
        'true',
      );

      // Outro arquivo, e outro resultado do mesmo arquivo.
      await openResult(user, /bird_spawn/);
      await focusOn('bird_spawn');
      await openResult(user, /jar_spawn_rate/);
      await focusOn('jar_spawn_rate');
      expect(scrolled).toHaveLength(3);

      // O arquivo relido depois de uma edição por fora não puxa o foco de volta.
      const box = await searchBox();
      await user.click(box);
      disk[SUPP] = `${SUPP_TEXT}novo = 1\n`;
      await act(async () => {
        await backend.emit('pack-changed', { packId: url.split('/').at(-1) ?? '', areas: [] });
      });
      await screen.findByRole('textbox', { name: 'novo', hidden: true });
      expect(document.activeElement).toBe(box);
      expect(scrolled).toHaveLength(3);
    });

    it('um filtro do formulário que esconde a chave é limpo', async () => {
      const user = userEvent.setup();
      openConfigs(`?arquivo=${SUPP}`);
      const filter = await screen.findByRole('searchbox', { name: 'Buscar neste arquivo' });
      await user.type(filter, 'other');
      await waitFor(() => {
        expect(screen.queryByRole('textbox', { name: 'jar_spawn_rate' })).toBeNull();
      });
      await user.type(await searchBox(), 'spawn');
      await openResult(user, /jar_spawn_rate/);
      await focusOn('jar_spawn_rate');
      expect(filter).toHaveProperty('value', '');
    });
  });

  it('mostra a leitura em andamento e busca de novo até o índice ficar pronto', async () => {
    const user = userEvent.setup();
    let calls = 0;
    const { backend } = openConfigs('', {
      answer: (args) => {
        if (args.query === '') return { status: READY, results: null, cancelled: false };
        calls += 1;
        return calls === 1
          ? results(GROUPS.slice(1), {
              status: { ...READY, ready: false, indexedFiles: 10, totalFiles: 40 },
            })
          : results(GROUPS);
      },
    });
    await user.type(await searchBox(), 'spawn');
    await screen.findByText(
      'Lendo as configs: 10 de 40 arquivos. Os resultados aparecem enquanto a leitura continua.',
    );
    await screen.findByRole('heading', { name: '1 resultado em 1 arquivo para “spawn”' });
    // Sem o evento: a situação "lendo" faz a tela perguntar de novo.
    await screen.findByRole('heading', { name: '3 resultados em 2 arquivos para “spawn”' });
    expect(screen.queryByText(/Lendo as configs/)).toBeNull();
    expect(searches(backend).filter((query) => query === 'spawn').length).toBeGreaterThan(1);
  });

  it('filtro "Só deste mod", resultados cortados e mais resultados no arquivo', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs('', {
      answer: (args) => {
        const answer = defaultAnswer(args);
        if (answer.results && args.modId === null) {
          answer.results.truncated = true;
          answer.results.groups = [{ ...GROUPS[0], total: 7 } as ConfigSearchGroup];
          answer.results.totalHits = 12;
          answer.results.totalFiles = 3;
        }
        return answer;
      },
    });
    await user.type(await searchBox(), 'spawn');
    await screen.findByRole('heading', { name: '12 resultados em 3 arquivos para “spawn”' });
    expect(screen.getByText('Mais 5 resultados neste arquivo')).toBeDefined();
    expect(
      screen.getByText(
        'Mostrando os primeiros 2 resultados. Use mais palavras ou o filtro por mod para ver o resto.',
      ),
    ).toBeDefined();

    const filter = screen.getByRole('combobox', { name: 'Só deste mod' });
    expect(
      within(filter)
        .getAllByRole('option')
        .map((option) => option.textContent),
    ).toEqual(['Todos os mods', 'Só do mod create', 'Só do mod supplementaries']);
    await user.selectOptions(filter, 'Só do mod create');
    await screen.findByRole('heading', { name: '1 resultado em 1 arquivo para “spawn”' });
    expect(backend.callsOf('config_search').at(-1)?.args.modId).toBe('create');
    expect(screen.queryByRole('region', { name: SUPP })).toBeNull();
  });

  it('"Só o que difere do pack" vale também para os resultados', async () => {
    const user = userEvent.setup();
    let cut = false;
    openConfigs('', {
      instance: true,
      differs: [CREATE],
      answer: (args) => {
        const response = defaultAnswer(args);
        // O limite acabou antes de chegar ao arquivo diferente do pack.
        return cut && response.results
          ? results(GROUPS.slice(0, 1), {
              results: {
                ...response.results,
                groups: GROUPS.slice(0, 1),
                totalFiles: 2,
                truncated: true,
              },
            })
          : response;
      },
    });
    await user.click(await screen.findByRole('button', { name: /Só o que difere do pack/ }));
    await user.type(await searchBox(), 'spawn');
    await screen.findByRole('heading', { name: '1 resultado em 1 arquivo para “spawn”' });
    expect(screen.getByRole('region', { name: CREATE })).toBeDefined();
    expect(screen.queryByRole('region', { name: SUPP })).toBeNull();

    // Sem o filtro, volta tudo.
    await user.click(screen.getByRole('button', { name: /Só o que difere do pack/ }));
    await screen.findByRole('heading', { name: '3 resultados em 2 arquivos para “spawn”' });
    await user.click(screen.getByRole('button', { name: /Só o que difere do pack/ }));

    // Com a resposta cortada, "nada" vale só para o que coube.
    cut = true;
    await user.clear(await searchBox());
    await user.type(await searchBox(), 'spawn');
    await screen.findByRole('heading', {
      name: 'Nada diferente do pack entre os primeiros resultados para “spawn”.',
    });
    expect(screen.getByText(/Use mais palavras ou o filtro por mod/)).toBeDefined();
  });

  it('sem resultado, Esc e Limpar busca', async () => {
    const user = userEvent.setup();
    openConfigs();
    const box = await searchBox();
    await user.type(box, 'zumbi');
    await screen.findByText('Nenhuma config com “zumbi”.');
    expect(
      screen.getByText(
        'Confira a grafia ou use menos palavras: cada palavra precisa aparecer na mesma chave, no comentário ou no valor dela.',
      ),
    ).toBeDefined();
    await user.keyboard('{Escape}');
    expect((box as HTMLInputElement).value).toBe('');
    expect(screen.queryByText(/Nenhuma config/)).toBeNull();
    expect(screen.getByText('Escolha um arquivo')).toBeDefined();

    await user.type(box, 'zumbi');
    await screen.findByText('Nenhuma config com “zumbi”.');
    // Dois "Limpar busca": no campo e no painel; o do painel limpa igual.
    const [, panelClear, ...rest] = screen.getAllByRole('button', { name: 'Limpar busca' });
    expect(rest).toHaveLength(0);
    if (!panelClear) throw new Error('Limpar busca do painel não encontrado');
    await user.click(panelClear);
    expect((box as HTMLInputElement).value).toBe('');
  });

  it('sem instância a busca é no pack; erro da busca com Tentar de novo', async () => {
    const user = userEvent.setup();
    let failures = 0;
    const { backend } = openConfigs('?origem=instancia', {
      answer: (args) => {
        if (args.query !== '' && failures === 0) {
          failures += 1;
          return ipcError(makeAppError(undefined, { detail: 'disco' }));
        }
        return {
          status: READY,
          results: args.query === '' ? null : results([]).results,
          cancelled: false,
        };
      },
    });
    // A instância ainda não existe: a seção explica e a busca procura no pack.
    await screen.findByText('Ainda não existe uma instância de teste');
    await user.type(await searchBox(), 'spawn');
    await screen.findByText('Não foi possível buscar nas configs.');
    expect(backend.callsOf('config_search').at(-1)?.args.origin).toBe('pack');
    await user.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    await screen.findByText('Nenhuma config com “spawn”.');
  });

  it('edição por fora: o índice relê só a busca; o vigia do pack, a árvore, o arquivo e o cabeçalho', async () => {
    const user = userEvent.setup();
    const { backend, url } = openConfigs(`?arquivo=${CREATE}`);
    await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
    await user.type(await searchBox(), 'spawn');
    await screen.findByRole('heading', { name: '3 resultados em 2 arquivos para “spawn”' });
    const before = {
      search: searches(backend).filter((query) => query === 'spawn').length,
      tree: backend.callsOf('config_overview').length,
      file: backend.callsOf('config_read').length,
      row: backend.callsOf('pack_get').length,
    };
    const packId = url.split('/').at(-1) ?? '';
    // O índice viu o arquivo novo (configs_search.rs): só a busca muda.
    await act(async () => {
      await backend.emit('config-index-changed', {
        packId,
        origin: 'pack',
        status: READY,
        changedFiles: 1,
        first: false,
      });
    });
    await waitFor(() => {
      expect(searches(backend).filter((query) => query === 'spawn').length).toBeGreaterThan(
        before.search,
      );
    });
    expect(backend.callsOf('config_overview').length).toBe(before.tree);
    expect(backend.callsOf('config_read').length).toBe(before.file);
    expect(backend.callsOf('pack_get').length).toBe(before.row);

    // O vigia da pasta, ligado em toda a tela do pack, avisa a mudança por fora (A-05).
    expect(backend.callsOf('pack_watch_start').length).toBeGreaterThan(0);
    await act(async () => {
      await backend.emit('pack-changed', { packId, areas: ['configs'], external: true });
    });
    await waitFor(() => {
      expect(backend.callsOf('config_overview').length).toBeGreaterThan(before.tree);
      expect(backend.callsOf('config_read').length).toBeGreaterThan(before.file);
      expect(backend.callsOf('pack_get').length).toBeGreaterThan(before.row);
    });

    // O índice pronto (sem mudança de arquivo) só relê a busca.
    const tree = backend.callsOf('config_overview').length;
    const count = searches(backend).filter((query) => query === 'spawn').length;
    await act(async () => {
      await backend.emit('config-index-changed', {
        packId,
        origin: 'pack',
        status: READY,
        changedFiles: 0,
        first: true,
      });
    });
    await waitFor(() => {
      expect(searches(backend).filter((query) => query === 'spawn').length).toBeGreaterThan(count);
    });
    expect(backend.callsOf('config_overview').length).toBe(tree);
  });

  it('várias chaves na mesma linha (tabela inline) aparecem todas, sem chave repetida', async () => {
    const user = userEvent.setup();
    const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const inline: ConfigSearchGroup = {
      path: CREATE,
      modId: 'create',
      hits: [hit(2, 'spawn.spawnA', '1'), hit(2, 'spawn.spawnB', '2')],
      total: 2,
    };
    openConfigs('', { answer: (args) => results(args.query === 'spawn' ? [inline] : []) });
    await user.type(await searchBox(), 'spawn');
    const group = await screen.findByRole('region', { name: CREATE });
    expect(within(group).getAllByRole('button')).toHaveLength(2);
    const repeated = errors.mock.calls.some((call) => String(call[0]).includes('same key'));
    errors.mockRestore();
    expect(repeated).toBe(false);
  });

  it('o arquivo relido depois de uma edição por fora não volta o cursor nem o foco para a linha', async () => {
    const user = userEvent.setup();
    const { backend, url, disk } = openConfigs(`?arquivo=${CREATE}&linha=4`);
    await screen.findByText(/linha 4, coluna 1/);
    const box = await searchBox();
    await user.click(box);
    expect(document.activeElement).toBe(box);

    disk[CREATE] = `${CREATE_TEXT}novo = 1\n`;
    const packId = url.split('/').at(-1) ?? '';
    await act(async () => {
      await backend.emit('pack-changed', { packId, areas: [] });
    });
    await waitFor(async () => {
      expect((await editorView()).state.sliceDoc()).toContain('novo = 1');
    });
    const view = await editorView();
    expect(view.state.doc.lineAt(view.state.selection.main.head).number).toBe(1);
    expect(document.activeElement).toBe(box);
  });

  it('o editor com alterações não salvas continua montado enquanto a busca está aberta', async () => {
    const user = userEvent.setup();
    openConfigs(`?arquivo=${CREATE}`);
    const view = await editorView();
    act(() => {
      view.dispatch({ changes: { from: view.state.doc.length, insert: '# meu\n' } });
    });
    await screen.findByText('1 linha alterada, ainda não salva');

    await user.type(await searchBox(), 'spawn');
    await screen.findByRole('heading', { name: '3 resultados em 2 arquivos para “spawn”' });
    // Outra linha do mesmo arquivo: não sai dele, então não pergunta nada.
    await user.click(screen.getByRole('button', { name: /disableWorldGen/ }));
    await screen.findByText(/linha 4, coluna 1/);
    expect(screen.queryByText('Sair sem salvar?')).toBeNull();
    expect(screen.getByText('1 linha alterada, ainda não salva')).toBeDefined();
    expect((await editorView()).state.sliceDoc()).toContain('# meu');

    // Outro arquivo com alterações não salvas: a guarda da C-02 pergunta antes.
    await user.click(await searchBox());
    await user.click(await screen.findByRole('button', { name: /bird_spawn/ }));
    await screen.findByText('Sair sem salvar?');
  });

  it('mantém os resultados da mesma busca quando a releitura é cancelada duas vezes', async () => {
    const user = userEvent.setup();
    let cancelled = false;
    const { backend, url } = openConfigs('', {
      answer: (args) =>
        cancelled && args.query !== ''
          ? { status: READY, results: null, cancelled: true }
          : defaultAnswer(args),
    });
    const box = await searchBox();
    await user.type(box, 'spawn');
    const title = '3 resultados em 2 arquivos para “spawn”';
    await screen.findByRole('heading', { name: title });

    cancelled = true;
    await act(async () => {
      await backend.emit('config-index-changed', {
        packId: url.split('/').at(-1) ?? '',
        origin: 'pack',
        status: READY,
        changedFiles: 1,
        first: false,
      });
    });
    const panel = await screen.findByRole('region', { busy: true, name: /spawn|Buscando/ });
    expect(within(panel).getByRole('heading', { name: title })).toBeDefined();
    expect(within(panel).getByRole('region', { name: CREATE })).toBeDefined();
    // A primeira, a releitura e a repetição dela; a de 500 ms pode já ter somado outras.
    expect(searches(backend).filter((query) => query === 'spawn').length).toBeGreaterThanOrEqual(3);

    await user.type(box, 'x');
    const next = await screen.findByRole('region', { name: 'Buscando…', busy: true });
    expect(within(next).queryByRole('region', { name: CREATE })).toBeNull();
  });

  it('repete a primeira busca cancelada antes de entregar uma resposta à tela', async () => {
    let calls = 0;
    const { row } = editorBackend({
      handlers: {
        config_search: () =>
          ++calls === 1 ? { status: READY, results: null, cancelled: true } : results(GROUPS),
      },
    });
    const queryClient = createQueryClient();
    const search = renderHook(() => useConfigSearch(row.id, 'pack', 'spawn', null), {
      wrapper: ({ children }: { children: ReactNode }) => (
        <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
      ),
    });
    await waitFor(() => {
      expect(search.result.current.data).toBeDefined();
    });
    expect(search.result.current.data?.cancelled).toBe(false);
    expect(search.result.current.data?.results?.totalHits).toBe(3);
    expect(calls).toBe(2);
  });
});
