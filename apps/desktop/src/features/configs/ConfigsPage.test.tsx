/**
 * Seção Configs (SPEC T12) no app inteiro, com um disco simulado que muda como o Rust:
 * `config_write` confere o `hash`, como a concorrência otimista de verdade.
 *
 * - árvore por origem, filtro por nome e arquivo aberto na URL;
 * - Salvar com diferenças (e sem, quando Configurações desliga), `Ctrl+S`, CRLF preservado;
 * - CA-T12-03: arquivo alterado fora do Warden → aviso com Recarregar, Ver diferenças e
 *   Sobrescrever, e nada é gravado sem escolha;
 * - guarda de alterações não salvas ao trocar de arquivo e de seção; trocar de vista só pergunta
 *   quando o editor vai mudar;
 * - o que foi digitado fica na tela quando a releitura falha ou o arquivo muda de lugar;
 * - fechar a janela com alterações não salvas pergunta antes (salvar, descartar ou continuar);
 * - voltar para a janela com Alt+Tab relê o arquivo e a comparação abertos, sem reler a lista;
 * - mover o cursor (ou trazer um arquivo no Comparar) não compara os textos de novo;
 * - Salvar termina com o arquivo gravado, sem esperar a releitura da lista;
 * - a config pessoal que só tem a cópia guardada aparece e pode deixar de ser pessoal;
 * - o arquivo que só a lista do pack mostra não vira pessoal, e o já marcado volta ao pack;
 * - o menu ⋯ da árvore: trazer para o pack e tirar do pack, por arquivo, por pasta e por grupo;
 * - avisos contextuais e arquivos só de leitura.
 */
import { EditorView } from '@codemirror/view';
import { mockWindows } from '@tauri-apps/api/mocks';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';

import type {
  ConfigComparison,
  ConfigContent,
  ConfigFile,
  GameState,
  KeyDifference,
  PlacedConfig,
} from '../../lib/ipc/bindings';
import type * as DiffModule from '../../lib/diff';
import { diffLines } from '../../lib/diff';
import { appErrorMessage } from '../../lib/ipc/errors';
import { axeComponent, axePage } from '../../test/axe';
import { deferred, ipcError, type Handler, type MockBackend } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { renderApp, renderWithProviders } from '../../test/render';
import { editorBackend, isPackOnly, overviewFromTree } from '../pack-editor/testing';
import { makeSettings } from '../settings/testing';
import { makeGame } from '../test/test.fixtures';
import type { PlaceActions } from './places/actions';
import { CompareView } from './places/CompareView';

// A conta das linhas é a de verdade; só dá para contar quantas vezes ela roda.
vi.mock('../../lib/diff', async (importOriginal) => {
  const original = await importOriginal<typeof DiffModule>();
  return { ...original, diffLines: vi.fn(original.diffLines) };
});

// O painel Detalhes abre sozinho em janelas largas (o jsdom começa com 1024 px).
window.innerWidth = 1440;

type Disk = Record<
  string,
  { text: string; hash: string; lineEnding?: ConfigContent['lineEnding'] }
>;

let counter = 0;
function hashOf(text: string): string {
  counter += 1;
  return `h${String(counter)}-${String(text.length)}`;
}

function entry(text: string, lineEnding: ConfigContent['lineEnding'] = 'lf') {
  return { text, hash: hashOf(text), lineEnding };
}

function listed(path: string, binary = false): ConfigFile {
  return { path, size: 10, modifiedAtMs: 1, binary };
}

interface Options {
  pack?: Disk;
  instance?: Disk | null;
  /** As cópias guardadas das configs pessoais (os dados do Warden, fora do pack e do teste). */
  stored?: Disk;
  loader?: string;
  minecraft?: string;
  diff?: boolean;
  readOnly?: Record<string, ConfigContent['readOnly']>;
  /** A primeira leitura de `config_tree` falha. */
  treeErrorOnce?: boolean;
  /** Enquanto devolver `true`, `config_overview` falha. */
  overviewFails?: () => boolean;
  /** Enquanto houver uma promessa, `config_overview` só responde quando ela terminar. */
  overviewWaits?: () => Promise<void> | undefined;
  /** O mesmo para `config_read`. */
  readWaits?: () => Promise<void> | undefined;
  /** `config_write` falha com um erro que não é de alteração por fora. */
  writeError?: boolean;
  /** `config_write` só responde quando esta promessa terminar. */
  writeWaits?: Promise<void>;
  /** O aviso de uma gravação do pack, emitido antes da resposta do Rust. */
  onPackWrite?: () => Promise<void>;
  /** Chaves diferentes entre o teste e o pack, por arquivo (`config_compare`). */
  differences?: Record<string, KeyDifference[]>;
  /** Resposta de `config_search`. */
  search?: Handler;
  /** `config_revert`, `config_unmark_personal`, `config_take_out` e `config_bring_many` falham. */
  placesFail?: boolean;
  /** Configs do pack que uma versão salva guarda como estão (`config_kept_in_versions`). */
  kept?: string[];
  /** Arquivos do teste que o pack não leva. */
  notBringable?: string[];
}

function isBinary(options: Options, path: string): boolean {
  return options.readOnly?.[path] === 'binary';
}

function openConfigs(path: string, options: Options = {}) {
  const disks = { pack: options.pack ?? {}, instance: options.instance ?? null } as Record<
    'pack' | 'instance',
    Disk | null
  >;
  const stored: Disk = { ...options.stored };
  const personal = ['options.txt', ...Object.keys(stored).map((path) => path.toLowerCase())];
  const outOfPack = (paths: string[]) => {
    const before = Object.entries(disks.pack ?? {});
    const left = before.filter(([path]) => !paths.includes(path));
    // A cópia guardada é a do teste ou, sem ela, a do pack.
    for (const [path, file] of before) {
      if (paths.includes(path)) stored[path] = disks.instance?.[path] ?? file;
    }
    disks.pack = Object.fromEntries(left);
    return before.length - left.length;
  };
  const placesError = () => ipcError(makeAppError({ domain: 'project', code: 'CONFIG_NOT_FOUND' }));
  let treeFailures = 0;
  const tree = (args: Record<string, unknown>) => {
    if (options.treeErrorOnce && treeFailures === 0) {
      treeFailures += 1;
      return ipcError(makeAppError(undefined, { detail: 'disco' }));
    }
    const disk = disks[args.origin as 'pack' | 'instance'];
    return {
      available: disk !== null,
      files: Object.keys(disk ?? {}).map((path) => listed(path, isBinary(options, path))),
      truncated: false,
    };
  };
  const { backend, row, url } = editorBackend({
    pack: { loader: options.loader ?? 'forge', minecraft: options.minecraft ?? '1.20.1' },
    handlers: {
      settings_get: () => makeSettings({ configDiffBeforeSave: options.diff ?? true }),
      config_personal_in_pack: () => personal.filter((path) => path in (disks.pack ?? {})),
      config_overview: async (args) => {
        await options.overviewWaits?.();
        if (options.overviewFails?.()) {
          return ipcError(makeAppError(undefined, { detail: 'disco' }));
        }
        const overview = await overviewFromTree(tree, args.packId, personal);
        return {
          ...overview,
          files: [
            ...overview.files.map((file) => {
              const keys = options.differences?.[file.path];
              if (options.notBringable?.includes(file.path)) return { ...file, bringable: false };
              return keys ? { ...file, differs: true, differences: keys.length } : file;
            }),
            ...Object.keys(stored)
              .filter((path) => !overview.files.some((file) => file.path === path))
              .map((path): PlacedConfig => ({
                ...listed(path),
                place: 'personal',
                inPack: false,
                inTest: path in (disks.instance ?? {}),
                differs: false,
                differences: 0,
                byKey: true,
                bringable: false,
                removable: false,
                packOnly: isPackOnly(path),
              })),
          ],
        };
      },
      config_compare: (args) =>
        ({
          path: String(args.path),
          byKey: true,
          keys: options.differences?.[String(args.path)] ?? [],
          lines: 0,
          packText: disks.pack?.[String(args.path)]?.text ?? null,
          testText: disks.instance?.[String(args.path)]?.text ?? null,
        }) satisfies ConfigComparison,
      ...(options.search ? { config_search: options.search } : {}),
      config_bring: () => ({ hash: 'x', size: 1, changed: true }),
      config_bring_many: (args) => {
        if (options.placesFail) return placesError();
        const paths = args.paths as string[];
        for (const path of paths) {
          const copy = disks.instance?.[path];
          if (copy) disks.pack = { ...disks.pack, [path]: copy };
        }
        return paths.length;
      },
      config_kept_in_versions: (args) =>
        (args.paths as string[]).filter((path) => options.kept?.includes(path)),
      config_take_out: (args) => {
        if (options.placesFail) return placesError();
        const paths = args.paths as string[];
        for (const path of paths) {
          const file = disks.pack?.[path];
          // A cópia do teste fica como está; se falta, é a do pack.
          if (file && disks.instance) disks.instance[path] ??= file;
        }
        disks.pack = Object.fromEntries(
          Object.entries(disks.pack ?? {}).filter(([path]) => !paths.includes(path)),
        );
        return paths.length;
      },
      config_revert: () =>
        options.placesFail ? placesError() : { hash: 'x', size: 1, changed: true },
      config_mark_personal: (args) => {
        personal.push((args.path as string).toLowerCase());
        return outOfPack([args.path as string]);
      },
      config_unmark_personal: (args) => {
        if (options.placesFail) return placesError();
        const path = args.path as string;
        personal.splice(personal.indexOf(path.toLowerCase()), 1);
        const copy = stored[path];
        if (copy && isPackOnly(path)) disks.pack = { [path]: copy, ...disks.pack };
        // Era o único exemplar: vai para o teste local antes de a cópia guardada ser apagada.
        if (copy && !disks.pack?.[path] && !disks.instance?.[path]) {
          disks.instance = { ...disks.instance, [path]: copy };
        }
        Reflect.deleteProperty(stored, path);
        return true;
      },
      config_keep_personal_out: (args) => outOfPack(args.paths as string[]),
      config_tree: tree,
      config_read: async (args) => {
        await options.readWaits?.();
        const disk = disks[args.origin as 'pack' | 'instance'] ?? {};
        const file = disk[args.path as string];
        if (!file) {
          return ipcError(
            makeAppError({ domain: 'project', code: 'CONFIG_NOT_FOUND' }, { detail: 'sumiu' }),
          );
        }
        const reason = options.readOnly?.[args.path as string] ?? null;
        return {
          path: args.path as string,
          text: reason === 'binary' ? null : file.text,
          hash: file.hash,
          size: file.text.length,
          lineEnding: file.lineEnding ?? 'lf',
          readOnly: reason,
          modifiedAtMs: 1,
        } satisfies ConfigContent;
      },
      config_write: async (args) => {
        await options.writeWaits;
        if (options.writeError) {
          return ipcError(makeAppError(undefined, { detail: 'disco' }));
        }
        const disk = disks[args.origin as 'pack' | 'instance'] ?? {};
        const file = disk[args.path as string];
        if (!file) {
          return ipcError(
            makeAppError({ domain: 'project', code: 'CONFIG_NOT_FOUND' }, { detail: 'sumiu' }),
          );
        }
        if (file.hash !== args.expectedHash) {
          return ipcError(makeAppError({ domain: 'project', code: 'FILE_CHANGED_ON_DISK' }));
        }
        const text = args.text as string;
        if (text === file.text) {
          return { hash: file.hash, size: text.length, changed: false };
        }
        disk[args.path as string] = { ...file, text, hash: hashOf(text) };
        if (args.origin === 'pack') await options.onPackWrite?.();
        return { hash: disk[args.path as string]?.hash, size: text.length, changed: true };
      },
    },
  });
  renderApp(`${url}/configs${path}`);
  /** O vigia avisa que as configs do pack mudaram por fora: a seção relê tudo. */
  const changedOutside = () =>
    act(() => backend.emit('pack-changed', { packId: row.id, areas: ['configs'], external: true }));
  return { backend, disks, url, row, changedOutside };
}

const CREATE = 'config/create-common.toml';
const CREATE_TEXT = '# Create\n[kinetics]\nmaxRotationSpeed = 256\n';

async function editorText(): Promise<HTMLElement> {
  return screen.findByRole('textbox', { name: /^Conteúdo de / });
}

/** Acrescenta texto ao fim do documento, pela API do CodeMirror (o jsdom não digita nele). */
async function type(text: string) {
  const textbox = await editorText();
  const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
  if (!view) throw new Error('editor do CodeMirror não encontrado');
  act(() => {
    view.dispatch({ changes: { from: view.state.doc.length, insert: text } });
  });
}

type Invoke = (command: string, args?: Record<string, unknown>, options?: unknown) => unknown;

/**
 * A janela do Tauri, com as regras do Rust (`tauri` 2.12.1, `manager/window.rs`, e
 * `commands/quit.rs`): com um ouvinte de `tauri://close-requested` **da janela**, fechar só
 * avisa a interface; com o jogo aberto, sai `game-quit-requested`; senão, a janela fecha.
 */
function simulateWindow(backend: MockBackend, game: GameState | null = null) {
  mockWindows('main');
  const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
    .__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  const listeners = new Set<unknown>();
  let closed = false;
  const requestClose = async () => {
    const held = listeners.size > 0;
    if (game) await backend.emit('game-quit-requested', { game });
    if (held) await backend.emit('tauri://close-requested', null);
    if (!held && !game) closed = true;
  };
  internals.invoke = async (command, args, options) => {
    if (command === 'plugin:window|close') return requestClose();
    const result = await invoke(command, args, options);
    if (args?.event === 'tauri://close-requested') {
      const target = args.target as { kind: string; label?: string } | undefined;
      if (command === 'plugin:event|listen' && target?.kind === 'Window') listeners.add(result);
      if (command === 'plugin:event|unlisten') listeners.delete(args.eventId);
    }
    return result;
  };
  return {
    clickClose: () => act(requestClose),
    closed: () => closed,
    listeners: () => listeners.size,
  };
}

/** Digita sem salvar e espera a janela passar a perguntar antes de fechar. */
async function typeAndHold(appWindow: ReturnType<typeof simulateWindow>) {
  await type('\nmeu = 1');
  await waitFor(() => {
    expect(appWindow.listeners()).toBe(1);
  });
}

describe('Configs (T12)', () => {
  it('lista a árvore do pack e abre o arquivo na URL; axe', async () => {
    const user = userEvent.setup();
    openConfigs('', {
      pack: {
        [CREATE]: entry(CREATE_TEXT),
        'config/jei/jei-client.ini': entry('a=1\n'),
      },
    });
    await screen.findByRole('heading', { level: 1, name: 'Configs' }, { timeout: 10_000 });
    // Sem instância de teste, a vista é o pack: só o que vai para os jogadores.
    const tree = await screen.findByRole('tree', { name: 'Configs que estão no pack' });
    expect(within(tree).getByRole('treeitem', { name: /create-common\.toml/ })).toBeDefined();
    expect(screen.getByRole('radio', { name: 'Do pack' }).getAttribute('aria-checked')).toBe(
      'true',
    );
    expect(screen.getByText('Escolha um arquivo')).toBeDefined();
    // O menu do pack continua aberto, com os nomes, e marca Configs como a atual.
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    expect(within(menu).getByText('Loja de mods').className).toBe('secmenu__name');
    expect(within(menu).getByRole('link', { current: 'page' }).textContent).toBe('Configs');
    expect(within(menu).getByText('Configs').className).toBe('secmenu__name');
    expect(await axePage(document.body)).toHaveNoViolations();

    await user.click(within(tree).getByRole('treeitem', { name: /^jei/ }));
    await user.click(await within(tree).findByRole('treeitem', { name: /jei-client\.ini/ }));
    await screen.findByRole('textbox', { name: 'Conteúdo de config/jei/jei-client.ini' });
    expect(screen.getByText(/Propriedades · UTF-8 · LF · linha 1, coluna 1/)).toBeDefined();
    // A faixa diz para onde o arquivo vai.
    expect(screen.getByText('Config do pack.')).toBeDefined();
  });

  it('mostra o estado vazio do pack sem configs; o teste local espera o primeiro teste', async () => {
    openConfigs('', { pack: {} });
    await screen.findByText('Este pack ainda não tem configs');
    const test = screen.getByRole('radio', { name: 'Do teste local' });
    expect(test.getAttribute('aria-disabled')).toBe('true');
    expect(test.getAttribute('title')).toBe(
      'O teste local aparece depois do primeiro teste do pack.',
    );
  });

  it('?origem=instancia sem instância: explica que ela nasce no primeiro teste', async () => {
    openConfigs('?origem=instancia', { pack: { [CREATE]: entry(CREATE_TEXT) } });
    await screen.findByText('Ainda não existe uma instância de teste');
  });

  it('estados de erro: lista que não se lê, arquivo que sumiu e gravação que falha', async () => {
    const user = userEvent.setup();
    openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
      treeErrorOnce: true,
      writeError: true,
      diff: false,
    });
    // A lista falha e "Tentar de novo" a relê.
    await screen.findByText('Não foi possível ler os arquivos.');
    await user.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    await screen.findByRole('treeitem', { name: /create-common\.toml/ });

    // A gravação falha sem ser por alteração externa: o erro aparece e o texto continua.
    await type('# x');
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('Não foi possível salvar create-common.toml.');
    expect(screen.queryByText('Este arquivo foi alterado fora do Warden.')).toBeNull();
    expect(screen.getByText('1 linha alterada, ainda não salva')).toBeDefined();
  });

  it('arquivo que não existe mais mostra o erro no lugar do editor', async () => {
    openConfigs('?arquivo=config/sumiu.toml', { pack: { [CREATE]: entry(CREATE_TEXT) } });
    await screen.findByText('Não foi possível abrir config/sumiu.toml.');
    expect(screen.queryByRole('textbox', { name: /^Conteúdo de / })).toBeNull();
  });

  it('abre o arquivo, salva mostrando as diferenças e grava com o hash da leitura', async () => {
    const user = userEvent.setup();
    const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
    });
    await editorText();
    const save = screen.getByRole('button', { name: 'Salvar' });
    expect(save).toHaveProperty('disabled', true);
    expect(screen.getByText('Sem alterações')).toBeDefined();

    await type('\nextra = 1');
    await waitFor(() => {
      expect(screen.getByText(/alterad[ao]s?, ainda não salvas?/)).toBeDefined();
    });
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Salvar create-common.toml?' });
    expect(within(dialog).getByText(/extra = 1/)).toBeDefined();
    expect(backend.callsOf('config_write')).toHaveLength(0);
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));

    await screen.findByText('create-common.toml salvo.');
    const call = backend.callsOf('config_write')[0];
    expect(call?.args.text).toBe(`${CREATE_TEXT}\nextra = 1`);
    expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}\nextra = 1`);
    await screen.findByText('Sem alterações');
  });

  it('com a confirmação desligada, Salvar grava direto', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
      diff: false,
    });
    await type('# fim');
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('create-common.toml salvo.');
    expect(backend.callsOf('config_write')).toHaveLength(1);
  });

  it('mover o cursor não compara o arquivo de novo; o rodapé conta as linhas digitadas', async () => {
    const user = userEvent.setup();
    openConfigs(`?arquivo=${CREATE}`, { pack: { [CREATE]: entry(CREATE_TEXT) }, diff: false });
    await screen.findByRole('textbox', { name: /^Conteúdo de / }, { timeout: 10_000 });
    await type('# um');
    await screen.findByText('1 linha alterada, ainda não salva');
    // As marcas do editor chegam com um pequeno atraso: depois delas, nada mais falta comparar.
    await waitFor(() => {
      expect(document.querySelectorAll('.cm-changed')).toHaveLength(1);
    });
    const textbox = await editorText();
    const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
    if (!view) throw new Error('editor do CodeMirror não encontrado');
    vi.mocked(diffLines).mockClear();
    for (let position = 1; position <= 20; position += 1) {
      act(() => {
        view.dispatch({ selection: { anchor: position } });
      });
    }
    expect(screen.getByText(/linha 3, coluna 1/)).toBeDefined();
    expect(diffLines).not.toHaveBeenCalled();

    // A contagem acompanha o texto e some na hora ao salvar.
    await type('\n# dois');
    await screen.findByText('2 linhas alteradas, ainda não salvas');
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('Sem alterações');
    expect(screen.queryByText(/ainda não salv/)).toBeNull();
    await type('\n# três');
    await screen.findByText('1 linha alterada, ainda não salva');
  });

  it('Ctrl+S grava uma vez só, dentro do editor e fora dele', async () => {
    const user = userEvent.setup();
    const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
      diff: false,
    });

    // Dentro do editor: o atalho chega primeiro ao CodeMirror e depois sobe até a janela.
    await type('# um');
    const textbox = await editorText();
    act(() => {
      textbox.focus();
    });
    await user.keyboard('{Control>}s{/Control}');
    await screen.findByText('Sem alterações');
    expect(backend.callsOf('config_write')).toHaveLength(1);
    expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}# um`);

    // Fora do editor: a árvore com o foco.
    await type('\n# dois');
    act(() => {
      screen.getByRole('treeitem', { name: /create-common\.toml/ }).focus();
    });
    await user.keyboard('{Control>}s{/Control}');
    await screen.findByText('Sem alterações');
    expect(backend.callsOf('config_write')).toHaveLength(2);
    expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}# um\n# dois`);
    expect(screen.queryByText('Este arquivo foi alterado fora do Warden.')).toBeNull();
  });

  describe('ui-configs-12: salvar não espera a releitura das outras configs', () => {
    const CONFLICT = 'Este arquivo foi alterado fora do Warden.';

    /** Se o aviso de conflito passou pela tela, mesmo por um instante. */
    function watchConflict() {
      let seen = false;
      const observer = new MutationObserver(() => {
        seen ||= document.body.textContent.includes(CONFLICT);
      });
      observer.observe(document.body, { childList: true, subtree: true, characterData: true });
      return () => {
        observer.disconnect();
        return seen;
      };
    }

    it('termina ao gravar; o digitado no meio fica e a gravação seguinte não dá conflito', async () => {
      const user = userEvent.setup();
      const writing = deferred<undefined>();
      const reading = deferred<undefined>();
      const options: Options = {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        diff: false,
        writeWaits: writing.promise,
      };
      const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, options);
      await screen.findByRole('textbox', { name: /^Conteúdo de / }, { timeout: 10_000 });
      await type('# um');
      const conflicted = watchConflict();
      // A partir daqui nenhuma releitura responde: nem a da lista, nem a do arquivo.
      options.overviewWaits = () => reading.promise;
      options.readWaits = () => reading.promise;

      await user.keyboard('{Control>}s{/Control}');
      await screen.findByRole('button', { name: 'Salvando…' });
      await type('\n# dois');
      writing.resolve(undefined);
      await screen.findByText('create-common.toml salvo.');
      const save = await screen.findByRole('button', { name: 'Salvar' });
      expect(save).toHaveProperty('disabled', false);
      expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}# um`);
      expect((await editorText()).textContent).toContain('# dois');

      await user.keyboard('{Control>}s{/Control}');
      await screen.findByText('Sem alterações');
      expect(backend.callsOf('config_write')).toHaveLength(2);
      expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}# um\n# dois`);

      // As releituras continuam em segundo plano e, ao chegar, não mudam o que está na tela.
      await type('\n# três');
      await act(async () => {
        reading.resolve(undefined);
        await reading.promise;
      });
      await screen.findByText('1 linha alterada, ainda não salva');
      expect((await editorText()).textContent).toContain('# três');
      expect(conflicted()).toBe(false);
    });

    it('recusada porque o arquivo mudou: só termina com o aviso de conflito na tela', async () => {
      const user = userEvent.setup();
      const reading = deferred<undefined>();
      const options: Options = { pack: { [CREATE]: entry(CREATE_TEXT) }, diff: false };
      const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, options);
      await type('# um');
      disks.pack = { [CREATE]: entry('# por fora\n') };
      options.overviewWaits = () => new Promise(() => undefined);
      options.readWaits = () => reading.promise;
      const reads = backend.callsOf('config_read').length;

      await user.keyboard('{Control>}s{/Control}');
      await waitFor(() => {
        expect(backend.callsOf('config_read').length).toBeGreaterThan(reads);
      });
      // O arquivo ainda está sendo relido: Salvar não volta sem dizer por que não gravou.
      expect(screen.getByRole('button', { name: 'Salvando…' })).toBeDefined();
      reading.resolve(undefined);
      await screen.findByText(CONFLICT);
      expect(await screen.findByRole('button', { name: 'Salvar' })).toHaveProperty(
        'disabled',
        true,
      );
    });

    it.each(['com aviso', 'sem aviso', 'na instância'] as const)(
      'salvar %s relê a lista uma vez e mantém o texto novo no editor',
      async (kind) => {
        const user = userEvent.setup();
        const reading = deferred<undefined>();
        const instance = kind === 'na instância';
        const options: Options = {
          pack: instance ? {} : { [CREATE]: entry(CREATE_TEXT) },
          instance: instance ? { [CREATE]: entry(CREATE_TEXT) } : null,
          diff: false,
        };
        const { backend, row } = openConfigs(
          `?arquivo=${CREATE}${instance ? '&origem=instancia' : ''}`,
          options,
        );
        if (kind === 'com aviso') {
          options.onPackWrite = () =>
            backend.emit('pack-changed', { packId: row.id, areas: ['configs'], external: false });
        }
        await type('# novo');
        const lists = backend.callsOf('config_overview').length;
        const files = backend.callsOf('config_read').length;
        options.overviewWaits = () => reading.promise;
        options.readWaits = () => reading.promise;

        await user.click(screen.getByRole('button', { name: 'Salvar' }));
        await screen.findByText('create-common.toml salvo.');
        expect(backend.callsOf('config_overview')).toHaveLength(lists + 1);
        expect(backend.callsOf('config_read')).toHaveLength(files + (kind === 'com aviso' ? 2 : 1));
        expect((await editorText()).textContent).toContain('# novo');
        await act(async () => {
          reading.resolve(undefined);
          await reading.promise;
        });
        expect((await editorText()).textContent).toContain('# novo');
      },
    );
  });

  it('preserva o fim de linha CRLF ao gravar (bytes do que não foi editado)', async () => {
    const user = userEvent.setup();
    const original = '# a\r\nx = 1\r\n';
    const { backend } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(original, 'crlf') },
      diff: false,
    });
    await type('y = 2');
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('create-common.toml salvo.');
    expect(backend.callsOf('config_write')[0]?.args.text).toBe(`${original}y = 2`);
    expect(screen.getByText(/CRLF/)).toBeDefined();
  });

  it('texto colado com outro fim de linha entra com o fim de linha do arquivo', async () => {
    const user = userEvent.setup();
    const original = '# a\r\nx = 1\r\n';
    const { backend } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(original, 'crlf') },
      diff: false,
    });
    const textbox = await editorText();
    const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
    if (!view) throw new Error('editor do CodeMirror não encontrado');
    act(() => {
      view.dispatch({ selection: { anchor: view.state.doc.length } });
    });
    // Colar de verdade: o evento passa pelo tratamento de colar do CodeMirror.
    const paste = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(paste, 'clipboardData', {
      value: { getData: (type: string) => (type === 'text/plain' ? 'y = 2\nz = 3\n' : '') },
    });
    act(() => {
      textbox.dispatchEvent(paste);
    });
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('create-common.toml salvo.');
    expect(backend.callsOf('config_write')[0]?.args.text).toBe(`${original}y = 2\r\nz = 3\r\n`);
  });

  it('CA-T12-03: arquivo alterado por fora → aviso, nada é gravado sem escolha', async () => {
    const user = userEvent.setup();
    const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
      diff: false,
    });
    await type('\nmeu = 1');
    // Outro programa grava o arquivo; o Warden só descobre ao tentar salvar.
    const outside = '# Create\n[kinetics]\nmaxRotationSpeed = 999\n';
    disks.pack = { ...disks.pack, [CREATE]: entry(outside) };
    await user.click(screen.getByRole('button', { name: 'Salvar' }));

    await screen.findByText('Este arquivo foi alterado fora do Warden.');
    expect(screen.getByText(/Escolha o que fazer antes de salvar/)).toBeDefined();
    expect(disks.pack[CREATE]?.text).toBe(outside);
    expect(screen.getByRole('button', { name: 'Salvar' })).toHaveProperty('disabled', true);

    // Ver diferenças mostra o disco contra o texto da pessoa.
    await user.click(screen.getByRole('button', { name: 'Ver diferenças' }));
    const diff = await screen.findByRole('dialog', { name: 'Diferenças com o arquivo no disco' });
    expect(within(diff).getByText(/maxRotationSpeed = 999/)).toBeDefined();
    await user.click(within(diff).getByRole('button', { name: 'Voltar' }));

    // Sobrescrever pede confirmação e só então grava o texto da pessoa.
    await user.click(screen.getByRole('button', { name: 'Sobrescrever' }));
    const confirm = await screen.findByRole('alertdialog', {
      name: 'Sobrescrever create-common.toml?',
    });
    await user.click(within(confirm).getByRole('button', { name: 'Sobrescrever o arquivo' }));
    await screen.findByText('create-common.toml salvo.');
    expect(disks.pack[CREATE]?.text).toBe(`${CREATE_TEXT}\nmeu = 1`);
    expect(backend.callsOf('config_write').length).toBeGreaterThanOrEqual(2);
  });

  it('Recarregar descarta as alterações depois de confirmar', async () => {
    const user = userEvent.setup();
    const { disks } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT) },
      diff: false,
    });
    await type('\nmeu = 1');
    const outside = '# novo\n';
    disks.pack = { ...disks.pack, [CREATE]: entry(outside) };
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('Este arquivo foi alterado fora do Warden.');

    await user.click(screen.getByRole('button', { name: 'Recarregar' }));
    const confirm = await screen.findByRole('alertdialog', {
      name: 'Recarregar create-common.toml?',
    });
    await user.click(within(confirm).getByRole('button', { name: 'Recarregar e descartar' }));
    await waitFor(() => {
      expect(screen.queryByText('Este arquivo foi alterado fora do Warden.')).toBeNull();
    });
    expect((await editorText()).textContent).toContain('# novo');
    expect(screen.getByText('Sem alterações')).toBeDefined();
  });

  it('com alterações não salvas, trocar de arquivo pede confirmação', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
      diff: false,
    });
    await type('\nx = 1');
    await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
    const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
    expect(within(ask).getByText(/tem alterações que ainda não foram salvas/)).toBeDefined();

    // Continuar editando fica no mesmo arquivo.
    await user.click(within(ask).getByRole('button', { name: 'Continuar editando' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(screen.getByRole('textbox', { name: `Conteúdo de ${CREATE}` })).toBeDefined();

    // Salvar e continuar grava e abre o outro.
    await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
    const again = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
    await user.click(within(again).getByRole('button', { name: 'Salvar e continuar' }));
    await screen.findByRole('textbox', { name: 'Conteúdo de config/outro.toml' });
    expect(backend.callsOf('config_write')).toHaveLength(1);
  });

  it('Descartar alterações segue para o outro arquivo sem gravar', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs(`?arquivo=${CREATE}`, {
      pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
    });
    await type('\nx = 1');
    await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
    const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
    await user.click(within(ask).getByRole('button', { name: 'Descartar alterações' }));
    await screen.findByRole('textbox', { name: 'Conteúdo de config/outro.toml' });
    expect(backend.callsOf('config_write')).toHaveLength(0);
  });

  describe('releitura com alterações não salvas', () => {
    const TYPED = '\nmeu = 1';

    async function expectTyped() {
      expect((await editorText()).textContent).toContain('meu = 1');
      expect(screen.getByText(/ainda não salvas?/)).toBeDefined();
    }

    it('o arquivo sumiu do disco: o texto continua, com o aviso; Descartar mostra o erro', async () => {
      const user = userEvent.setup();
      const { disks, changedOutside } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
        diff: false,
      });
      await type(TYPED);
      const { [CREATE]: gone, ...rest } = disks.pack ?? {};
      disks.pack = rest;
      await changedOutside();
      await screen.findByText(/Não foi possível reler este arquivo/);
      await expectTyped();

      // Salvar não tem onde gravar: o erro aparece e o texto fica.
      await user.click(screen.getByRole('button', { name: 'Salvar' }));
      await screen.findByText('Não foi possível salvar create-common.toml.');
      await expectTyped();

      // O arquivo volta: o aviso sai e o texto é o mesmo.
      if (gone) disks.pack = { ...rest, [CREATE]: gone };
      await user.click(screen.getByRole('button', { name: 'Tentar de novo' }));
      await waitFor(() => {
        expect(screen.queryByText(/Não foi possível reler este arquivo/)).toBeNull();
      });
      await expectTyped();

      // Sem nada digitado, o arquivo que sumiu mostra o erro no lugar do editor.
      disks.pack = rest;
      await changedOutside();
      await screen.findByText(/Não foi possível reler este arquivo/);
      await user.click(screen.getByRole('button', { name: 'Desfazer as alterações' }));
      const confirm = await screen.findByRole('alertdialog');
      await user.click(within(confirm).getByRole('button', { name: 'Desfazer as alterações' }));
      await screen.findByText(`Não foi possível abrir ${CREATE}.`);
    });

    it('a lista não pôde ser relida: o texto continua, com o aviso', async () => {
      let fails = false;
      const { changedOutside } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        overviewFails: () => fails,
      });
      await type(TYPED);
      fails = true;
      await changedOutside();
      await screen.findByText(/Não foi possível reler a lista de configs/);
      await expectTyped();
    });

    it('arquivo do pack que passa a existir no teste: o editor fica no pack até salvar', async () => {
      const user = userEvent.setup();
      const { backend, disks, changedOutside } = openConfigs(
        `?origem=instancia&arquivo=${CREATE}`,
        {
          pack: { [CREATE]: entry(CREATE_TEXT) },
          instance: { 'config/outro.toml': entry('b = 1\n') },
          diff: false,
        },
      );
      await type(TYPED);
      disks.instance = { ...disks.instance, [CREATE]: entry('# do teste\n') };
      const before = backend.callsOf('config_overview').length;
      await changedOutside();
      await waitFor(() => {
        expect(backend.callsOf('config_overview').length).toBeGreaterThan(before);
      });
      await expectTyped();
      await user.click(screen.getByRole('button', { name: 'Salvar' }));
      await screen.findByText('create-common.toml salvo.');
      expect(backend.callsOf('config_write')[0]?.args.origin).toBe('pack');
      expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}${TYPED}`);
      // Sem nada a perder, a vista volta a mostrar o arquivo do teste.
      await waitFor(async () => {
        expect((await editorText()).textContent).toContain('# do teste');
      });
    });

    it('no Comparar, o arquivo que ganha cópia no teste não troca o editor', async () => {
      const { backend, disks, changedOutside } = openConfigs(`?origem=comparar&arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        instance: { 'config/outro.toml': entry('b = 1\n') },
      });
      await type(TYPED);
      disks.instance = { ...disks.instance, [CREATE]: entry('# do teste\n') };
      const before = backend.callsOf('config_overview').length;
      await changedOutside();
      await waitFor(() => {
        expect(backend.callsOf('config_overview').length).toBeGreaterThan(before);
      });
      await expectTyped();
    });

    it('instância de teste recriada: o texto do arquivo do teste continua', async () => {
      const user = userEvent.setup();
      const { disks, changedOutside } = openConfigs(`?origem=instancia&arquivo=${CREATE}`, {
        pack: { 'config/outro.toml': entry('b = 1\n') },
        instance: { [CREATE]: entry(CREATE_TEXT) },
      });
      await type(TYPED);
      disks.instance = null;
      await changedOutside();
      await screen.findByText(/Não foi possível reler este arquivo/);
      await expectTyped();

      // Sair para outro arquivo continua pedindo confirmação, e então a tela segue.
      await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Descartar alterações' }));
      await screen.findByText('Ainda não existe uma instância de teste');
    });

    it('trocar de vista com o mesmo editor não pergunta, e o texto segue protegido', async () => {
      const user = userEvent.setup();
      const { disks, changedOutside } = openConfigs(`?origem=pack&arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        instance: { 'config/outro.toml': entry('b = 1\n') },
      });
      await type(TYPED);
      // O arquivo só existe no pack: a outra vista mostra o mesmo editor.
      await user.click(screen.getByRole('radio', { name: 'Do teste local' }));
      await waitFor(() => {
        expect(
          screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked'),
        ).toBe('true');
      });
      expect(screen.queryByRole('alertdialog')).toBeNull();
      await expectTyped();

      // Na vista nova, a releitura que falha também não leva o texto.
      disks.pack = {};
      await changedOutside();
      await screen.findByText(/Não foi possível reler este arquivo/);
      await expectTyped();
    });

    it.each([
      { caso: 'virou binário', reason: 'binary', onDisk: '\u0000' },
      { caso: 'saiu do UTF-8', reason: 'notUtf8', onDisk: 'a = "\uFFFD"\n' },
      { caso: 'passou de 2 MB', reason: 'tooLarge', onDisk: '# grande\n' },
    ] as const)('o arquivo $caso: manda copiar o texto antes de recarregar', async (change) => {
      const user = userEvent.setup();
      const readOnly: Record<string, ConfigContent['readOnly']> = {};
      const { disks, changedOutside } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        readOnly,
      });
      await type(TYPED);
      disks.pack = { [CREATE]: entry(change.onDisk) };
      readOnly[CREATE] = change.reason;
      await changedOutside();
      await screen.findByText('Este arquivo foi alterado fora do Warden.');
      expect(
        screen.getByText(
          `Outro programa mudou ${CREATE}, e o Warden não consegue mais gravar nele. Copie o que você escreveu antes de recarregar.`,
        ),
      ).toBeDefined();
      expect(screen.queryByText(/Escolha o que fazer antes de salvar/)).toBeNull();
      await expectTyped();
      // O Warden não grava por cima de um arquivo que ele não edita: só resta recarregar.
      expect(screen.queryByRole('button', { name: 'Sobrescrever' })).toBeNull();
      expect(screen.queryByRole('button', { name: 'Ver diferenças' })).toBeNull();

      await user.click(screen.getByRole('button', { name: 'Recarregar' }));
      const confirm = await screen.findByRole('alertdialog');
      await user.click(within(confirm).getByRole('button', { name: 'Recarregar e descartar' }));
      await waitFor(() => {
        expect(screen.queryByRole('button', { name: 'Salvar' })).toBeNull();
      });
      expect(screen.queryByText(/meu = 1/)).toBeNull();
      // Do binário não há texto para mostrar; os outros abrem só para leitura.
      expect(screen.queryAllByRole('textbox', { name: /^Conteúdo de / })).toHaveLength(
        change.reason === 'binary' ? 0 : 1,
      );
    });
  });

  describe('fechar a janela', () => {
    it('sem alterações, a janela fecha na hora, sem ouvinte nenhum', async () => {
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend);
      await editorText();
      expect(appWindow.listeners()).toBe(0);
      await appWindow.clickClose();
      expect(appWindow.closed()).toBe(true);
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });

    it('com alterações pergunta; Continuar editando mantém a janela e o texto', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      // Pergunta de novo a cada tentativa.
      for (let attempt = 0; attempt < 2; attempt += 1) {
        await appWindow.clickClose();
        const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
        await user.click(within(ask).getByRole('button', { name: 'Continuar editando' }));
        expect(screen.queryByRole('alertdialog')).toBeNull();
      }
      expect(appWindow.closed()).toBe(false);
      expect((await editorText()).textContent).toContain('meu = 1');
      expect(backend.callsOf('config_write')).toHaveLength(0);
    });

    it('Salvar e fechar grava uma vez e fecha', async () => {
      const user = userEvent.setup();
      const { backend, disks } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      expect(await axePage(document.body)).toHaveNoViolations();
      await user.click(within(ask).getByRole('button', { name: 'Salvar e fechar' }));
      await waitFor(() => {
        expect(appWindow.closed()).toBe(true);
      });
      expect(backend.callsOf('config_write')).toHaveLength(1);
      expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}\nmeu = 1`);
    });

    it('enquanto Salvar e fechar grava, a pergunta fica aberta e ocupada; a janela espera', async () => {
      const user = userEvent.setup();
      const writing = deferred<undefined>();
      const { backend, row, disks } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        writeWaits: writing.promise,
      });
      const appWindow = simulateWindow(backend, makeGame(row.id, 'running'));
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Salvar e fechar' }));
      await waitFor(() => {
        expect(backend.callsOf('config_write')).toHaveLength(1);
      });

      // Ninguém digita, desiste nem pede para sair de novo no meio da gravação.
      const game = 'Fechar o Warden com o jogo aberto?';
      expect(ask.isConnected).toBe(true);
      const saving = within(ask).getByRole('button', { name: 'Salvando…' });
      expect(saving.getAttribute('aria-busy')).toBe('true');
      for (const button of within(ask).getAllByRole('button')) {
        expect(button).toHaveProperty('disabled', true);
      }
      await user.keyboard('{Escape}');
      await appWindow.clickClose();
      expect(ask.isConnected).toBe(true);
      expect(screen.queryByText(game)).toBeNull();

      await act(async () => {
        writing.resolve(undefined);
        await writing.promise;
      });
      const quit = await screen.findByRole('alertdialog', { name: game });
      expect(ask.isConnected).toBe(false);
      expect(backend.callsOf('config_write')).toHaveLength(1);
      expect(disks.pack?.[CREATE]?.text).toBe(`${CREATE_TEXT}\nmeu = 1`);

      // Desistiu de fechar: o que se digita depois volta a segurar a janela, com a pergunta livre.
      await user.keyboard('{Escape}');
      await waitFor(() => {
        expect(quit.isConnected).toBe(false);
      });
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const again = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      expect(within(again).getByRole('button', { name: 'Salvar e fechar' })).toHaveProperty(
        'disabled',
        false,
      );
    });

    it('fechar a janela enquanto Salvar e continuar grava não pergunta de novo no outro arquivo', async () => {
      const user = userEvent.setup();
      const writing = deferred<undefined>();
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
        writeWaits: writing.promise,
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Salvar e continuar' }));
      await waitFor(() => {
        expect(backend.callsOf('config_write')).toHaveLength(1);
      });
      await user.keyboard('{Escape}');
      await appWindow.clickClose();
      expect(ask.isConnected).toBe(true);

      await act(async () => {
        writing.resolve(undefined);
        await writing.promise;
      });
      await screen.findByRole('textbox', { name: 'Conteúdo de config/outro.toml' });
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect(appWindow.closed()).toBe(false);
    });

    it('Descartar alterações fecha sem gravar', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Descartar alterações' }));
      await waitFor(() => {
        expect(appWindow.closed()).toBe(true);
      });
      expect(backend.callsOf('config_write')).toHaveLength(0);
    });

    it('se a gravação falha, a janela continua aberta com o texto e o erro', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
        writeError: true,
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Salvar e fechar' }));
      await screen.findByText('Não foi possível salvar create-common.toml.');
      expect(appWindow.closed()).toBe(false);
      expect(appWindow.listeners()).toBe(1);
      // A pergunta sai da frente do erro, que não é de valor recusado.
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect(screen.queryByText(/^Corrija o valor de/)).toBeNull();
      expect((await editorText()).textContent).toContain('meu = 1');
    });

    it('com o jogo aberto, resolve a config primeiro e depois pergunta sobre o jogo', async () => {
      const user = userEvent.setup();
      const { backend, row } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend, makeGame(row.id, 'running'));
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      // Uma pergunta de cada vez.
      expect(screen.queryByText('Fechar o Warden com o jogo aberto?')).toBeNull();
      await user.click(within(ask).getByRole('button', { name: 'Salvar e fechar' }));
      await screen.findByRole('alertdialog', { name: 'Fechar o Warden com o jogo aberto?' });
      expect(backend.callsOf('config_write')).toHaveLength(1);
      expect(appWindow.closed()).toBe(false);
    });

    it('com o jogo aberto, descartar e desistir de fechar deixa o arquivo como está salvo', async () => {
      const user = userEvent.setup();
      const { backend, row } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT) },
      });
      const appWindow = simulateWindow(backend, makeGame(row.id, 'running'));
      await typeAndHold(appWindow);
      await appWindow.clickClose();
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Descartar alterações' }));
      const game = await screen.findByRole('alertdialog', {
        name: 'Fechar o Warden com o jogo aberto?',
      });
      await user.keyboard('{Escape}');
      await waitFor(() => {
        expect(game.isConnected).toBe(false);
      });
      expect(appWindow.closed()).toBe(false);
      expect((await editorText()).textContent).not.toContain('meu = 1');
      // Voltou a digitar: a janela volta a perguntar.
      await typeAndHold(appWindow);
    });

    it('depois de salvar ou de sair do arquivo, a janela volta a fechar na hora', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
        diff: false,
      });
      const appWindow = simulateWindow(backend);
      await typeAndHold(appWindow);
      await user.click(screen.getByRole('button', { name: 'Salvar' }));
      await waitFor(() => {
        expect(appWindow.listeners()).toBe(0);
      });
      await typeAndHold(appWindow);
      await user.click(screen.getByRole('treeitem', { name: /outro\.toml/ }));
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Descartar alterações' }));
      await screen.findByRole('textbox', { name: 'Conteúdo de config/outro.toml' });
      await waitFor(() => {
        expect(appWindow.listeners()).toBe(0);
      });
      await appWindow.clickClose();
      expect(appWindow.closed()).toBe(true);
    });
  });

  it('mostra os avisos do Forge, do NeoForge, do serverconfig e do options.txt', async () => {
    openConfigs('?arquivo=config/mod-server.toml', {
      pack: { 'config/mod-server.toml': entry('a = 1\n') },
      loader: 'neoforge',
      minecraft: '1.21.1',
    });
    await editorText();
    const list = screen.getByRole('list', { name: 'Avisos sobre este arquivo' });
    expect(list.textContent).toContain('Este tipo de config vale por mundo.');
    expect(list.textContent).toContain('O jogo pode reescrever este arquivo');
    expect(list.textContent).toContain('Valores fora da faixa voltam ao padrão');
  });

  it('options.txt no pack avisa que substitui as preferências de quem joga', async () => {
    openConfigs('?arquivo=options.txt', {
      pack: { 'options.txt': entry('fov:70\n') },
      loader: 'fabric',
    });
    await editorText();
    expect(
      screen.getByText('Este arquivo substitui as preferências de quem já joga o pack.'),
    ).toBeDefined();
  });

  it('arquivo só de leitura abre sem Salvar e explica o motivo', async () => {
    openConfigs('?arquivo=config/grande.json', {
      pack: { 'config/grande.json': entry('{}\n') },
      readOnly: { 'config/grande.json': 'tooLarge' },
    });
    await editorText();
    expect(screen.getByText(/Arquivo acima de 2 MB: abre só para leitura/)).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Salvar' })).toBeNull();
  });

  it('mostra os demais arquivos do pack; servers.dat aparece como binário, sem edição', async () => {
    const user = userEvent.setup();
    openConfigs('', {
      pack: {
        [CREATE]: entry(CREATE_TEXT),
        'notas.txt': entry('lembrar\n'),
        'patchouli_books/guia/livro.json': entry('{}\n'),
        'servers.dat': entry('\u0000'),
      },
      readOnly: { 'servers.dat': 'binary' },
    });
    const tree = await screen.findByRole(
      'tree',
      { name: 'Configs que estão no pack' },
      { timeout: 10_000 },
    );
    expect(within(tree).getByRole('treeitem', { name: /notas\.txt/ })).toBeDefined();
    expect(within(tree).getByRole('treeitem', { name: /patchouli_books\/guia/ })).toBeDefined();
    const servers = within(tree).getByRole('treeitem', { name: /servers\.dat/ });
    expect(servers.textContent).toContain('binário, sem edição');
    expect(within(tree).getByRole('treeitem', { name: /notas\.txt/ }).textContent).not.toContain(
      'binário',
    );

    await user.click(servers);
    expect(
      await screen.findAllByText(
        'Arquivo binário (como servers.dat): o Warden não mostra nem edita.',
      ),
    ).not.toHaveLength(0);
    expect(screen.queryByRole('textbox', { name: /^Conteúdo de / })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Salvar' })).toBeNull();

    // Os de texto abrem no editor.
    await user.click(within(tree).getByRole('treeitem', { name: /notas\.txt/ }));
    await screen.findByRole('textbox', { name: 'Conteúdo de notas.txt' });
  });

  it('instância de teste: a faixa diz que é só do teste e grava na origem da instância', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs('?origem=instancia&arquivo=config/a.toml', {
      pack: {},
      instance: { 'config/a.toml': entry('a = 1\n') },
      diff: false,
    });
    await screen.findByText('Só no teste local.');
    await type('b = 2');
    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    await screen.findByText('a.toml salvo.');
    expect(backend.callsOf('config_write')[0]?.args.origin).toBe('instance');
  });
});

/** A faixa do lugar que tem esse texto. */
function bandOf(text: string): HTMLElement {
  const band = screen.getByText(text).closest<HTMLElement>('.band');
  if (!band) throw new Error(`faixa com "${text}" não encontrada`);
  return band;
}

const DH = 'config/DistantHorizons.toml';
const DH_PACK = '[quality]\nlodDistance = 256\n[ssao]\nenableSsao = true\n';
const DH_TEST = '[quality]\nlodDistance = 128\n[ssao]\nenableSsao = false\n';
const DH_KEYS: KeyDifference[] = [
  { key: 'quality.lodDistance', pack: '256', test: '128', perKey: true },
  { key: 'ssao.enableSsao', pack: 'true', test: 'false', perKey: true },
];

/** Um pack testado: as configs do pack, as que o jogo criou e o options.txt pessoal. */
function tested(path = '', options: Options = {}) {
  return openConfigs(path, {
    pack: {
      [DH]: entry(DH_PACK),
      'config/crash_assistant/config.toml': entry('[general]\nx = 1\n'),
    },
    instance: {
      [DH]: entry(DH_TEST),
      'config/crash_assistant/config.toml': entry('[general]\nx = 1\n'),
      [CREATE]: entry(CREATE_TEXT),
      'options.txt': entry('renderDistance:12\n'),
    },
    differences: { [DH]: DH_KEYS },
    diff: false,
    ...options,
  });
}

const PLACES_ERROR = appErrorMessage(makeAppError({ domain: 'project', code: 'CONFIG_NOT_FOUND' }));

type User = ReturnType<typeof userEvent.setup>;

/** O painel Detalhes, aberto pelo botão se estiver recolhido (a escolha vale para a seção toda). */
async function openDetails(user: User) {
  const toggle = await screen.findByRole('button', { name: 'Detalhes' }, { timeout: 10_000 });
  if (toggle.getAttribute('aria-expanded') !== 'true') await user.click(toggle);
  return screen.findByRole('complementary', { name: 'Detalhes' });
}

/** Confirma "Marcar como pessoal" pelo painel Detalhes. */
async function markFromDetails(user: User) {
  const details = await openDetails(user);
  await user.click(within(details).getByRole('button', { name: 'Marcar como pessoal' }));
  const ask = await screen.findByRole('alertdialog');
  await user.click(within(ask).getByRole('button', { name: 'Marcar como pessoal' }));
  await waitFor(() => {
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });
}

describe('Configs em três grupos (P9, P7; ADR-0067)', () => {
  it('o teste local junta o pack, o que o jogo criou e as preferências pessoais; axe', async () => {
    tested();
    // Com a instância, a seção abre no teste local, onde os mods criam as configs.
    const pack = await screen.findByRole(
      'tree',
      { name: 'Configs que estão no pack' },
      { timeout: 10_000 },
    );
    expect(screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked')).toBe(
      'true',
    );
    const dh = within(pack).getByRole('treeitem', { name: /DistantHorizons\.toml/ });
    expect(dh.textContent).toContain('2 chaves diferentes do pack');
    const onlyTest = screen.getByRole('tree', { name: 'Configs que estão só no teste' });
    expect(within(onlyTest).getByRole('treeitem', { name: /create-common\.toml/ })).toBeDefined();
    const personal = screen.getByRole('tree', { name: 'Preferências pessoais' });
    expect(within(personal).getByRole('treeitem', { name: /Opções do jogo/ })).toBeDefined();
    // As pessoais não estão em nenhum outro grupo.
    expect(within(onlyTest).queryByRole('treeitem', { name: /options\.txt/ })).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('a vista vira o teste local na releitura e as pastas abertas continuam abertas', async () => {
    const user = userEvent.setup();
    const script = 'kubejs/server_scripts/receitas.js';
    const { disks } = openConfigs('', { pack: { [script]: entry('// a\n') } });
    const inPack = { name: 'Configs que estão no pack' };
    const tree = await screen.findByRole('tree', inPack, { timeout: 10_000 });
    await user.click(within(tree).getByRole('treeitem', { name: /server_scripts/ }));
    expect(within(tree).getByRole('treeitem', { name: /receitas\.js/ })).toBeDefined();

    // O primeiro teste cria a instância; a lista na tela ainda é a de antes dele.
    disks.instance = { [script]: entry('// a\n') };
    await user.click(screen.getByRole('button', { name: 'Reler os arquivos' }));
    await waitFor(() => {
      expect(
        screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked'),
      ).toBe('true');
    });
    expect(
      within(screen.getByRole('tree', inPack)).getByRole('treeitem', { name: /receitas\.js/ }),
    ).toBeDefined();
  });

  it('"Diferente do pack" e as setas do teclado andam pela árvore', async () => {
    const user = userEvent.setup();
    tested();
    await screen.findByRole('tree', { name: 'Configs que estão no pack' }, { timeout: 10_000 });
    const filter = screen.getByRole('button', { name: /Só o que difere do pack/ });
    expect(filter.textContent).toContain('1');
    await user.click(filter);
    expect(filter.getAttribute('aria-pressed')).toBe('true');
    expect(screen.queryByRole('treeitem', { name: /crash_assistant/ })).toBeNull();
    expect(screen.queryByRole('treeitem', { name: /create-common/ })).toBeNull();
    expect(screen.getByRole('treeitem', { name: /DistantHorizons/ })).toBeDefined();
    await user.click(filter);

    // Um item só fica no Tab; as setas andam entre os itens.
    const first = screen.getAllByRole('treeitem')[0];
    expect(first?.tabIndex).toBe(0);
    first?.focus();
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(screen.getAllByRole('treeitem')[1]);
  });

  describe('a pasta do arquivo aberto', () => {
    const inTest = { name: 'Configs que estão só no teste' };
    const inPack = { name: 'Configs que estão no pack' };
    const folder = (tree: { name: string }, name = /^config/) =>
      within(screen.getByRole('tree', tree)).getByRole('treeitem', { name });
    const tabStops = () => screen.getAllByRole('treeitem').filter((item) => item.tabIndex === 0);

    it('fecha pelo clique e pelas setas, só no grupo dela, e fica no Tab', async () => {
      const user = userEvent.setup();
      tested(`?origem=instancia&arquivo=${CREATE}`);
      await screen.findByRole('tree', inTest, { timeout: 10_000 });
      expect(tabStops()).toEqual([
        within(screen.getByRole('tree', inTest)).getByRole('treeitem', { name: /create-common/ }),
      ]);

      await user.click(folder(inTest));
      expect(folder(inTest).getAttribute('aria-expanded')).toBe('false');
      expect(screen.queryByRole('treeitem', { name: /create-common/ })).toBeNull();
      expect(folder(inPack).getAttribute('aria-expanded')).toBe('true');
      expect(tabStops()).toEqual([folder(inTest)]);

      await user.keyboard('{ArrowRight}');
      expect(folder(inTest).getAttribute('aria-expanded')).toBe('true');
      await user.keyboard('{ArrowDown}');
      const file = screen.getByRole('treeitem', { name: /create-common/ });
      expect(document.activeElement).toBe(file);
      expect(tabStops()).toEqual([file]);
      await user.keyboard('{ArrowUp}{ArrowLeft}');
      expect(folder(inTest).getAttribute('aria-expanded')).toBe('false');
      expect(tabStops()).toEqual([folder(inTest)]);

      // Depois de andar com as setas, o clique em outra pasta não deixa dois itens no Tab.
      await user.keyboard('{Home}');
      expect(tabStops()).toEqual([folder(inPack)]);
      await user.click(folder(inTest));
      expect(tabStops()).toEqual([folder(inTest)]);
    });

    it('abre de novo quando outro arquivo dela é aberto por fora da árvore', async () => {
      const user = userEvent.setup();
      const other = 'config/outra.toml';
      const hit = (path: string) => ({
        path,
        modId: null,
        total: 1,
        hits: [
          {
            line: 1,
            field: 'key' as const,
            key: { parts: [{ text: `spawn em ${path}`, marked: false }] },
            label: null,
            value: null,
            comment: null,
            text: null,
            changed: false,
          },
        ],
      });
      const search: Handler = (args) => ({
        status: { available: true, ready: true, indexedFiles: 2, totalFiles: 2, entries: 2 },
        cancelled: false,
        results:
          args.query === ''
            ? null
            : {
                groups: [hit(CREATE), hit(other)],
                totalHits: 2,
                totalFiles: 2,
                truncated: false,
                mods: [],
              },
      });
      openConfigs(`?arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), [other]: entry('spawn = 1\n') },
        search,
      });
      await screen.findByRole('tree', inPack, { timeout: 10_000 });
      const box = screen.getByRole('searchbox', { name: 'Buscar em todas as configs' });
      await user.click(folder(inPack));
      expect(folder(inPack).getAttribute('aria-expanded')).toBe('false');
      // Outro arquivo da pasta, e depois o que já está aberto (a URL só ganha a linha).
      for (const path of [other, other, CREATE]) {
        await user.clear(box);
        await user.type(box, 'spawn');
        await user.click(await screen.findByRole('button', { name: new RegExp(`em ${path}`) }));
        await waitFor(() => {
          expect(folder(inPack).getAttribute('aria-expanded')).toBe('true');
        });
        expect(tabStops()).toEqual([
          screen.getByRole('treeitem', { name: new RegExp(path.replace('config/', '')) }),
        ]);
        await user.click(folder(inPack));
        expect(folder(inPack).getAttribute('aria-expanded')).toBe('false');
      }
    });
  });

  it('teste diferente do pack: faixa, Trazer só as chaves e Detalhes com as diferenças', async () => {
    const user = userEvent.setup();
    const { backend } = tested(`?origem=instancia&arquivo=${DH}`);
    await screen.findByText(/2 chaves estão diferentes do pack/, undefined, { timeout: 10_000 });
    const details = screen.getByRole('complementary', { name: 'Detalhes' });
    expect(within(details).getByText('quality.lodDistance')).toBeDefined();
    expect(within(details).getByText('2 diferenças do pack')).toBeDefined();
    // O Texto marca as linhas diferentes do pack.
    await waitFor(() => {
      expect(document.querySelectorAll('.cm-packdiff').length).toBe(2);
    });

    await user.click(screen.getByRole('button', { name: 'Trazer as 2 para o pack' }));
    await waitFor(() => {
      expect(backend.callsOf('config_bring')).toHaveLength(1);
    });
    expect(backend.callsOf('config_bring')[0]?.args).toMatchObject({
      path: DH,
      keys: ['quality.lodDistance', 'ssao.enableSsao'],
    });
    await screen.findByText('DistantHorizons.toml foi para o pack.');

    // Detalhes recolhe pelo botão.
    await user.click(screen.getByRole('button', { name: 'Detalhes' }));
    expect(screen.queryByRole('complementary', { name: 'Detalhes' })).toBeNull();
  });

  it('Comparar: teste e pack lado a lado, → traz a chave e ← volta ao do pack', async () => {
    const user = userEvent.setup();
    const { backend } = tested(`?origem=comparar&arquivo=${DH}`);
    const region = await screen.findByRole(
      'region',
      { name: 'Comparar o teste local com o pack' },
      { timeout: 10_000 },
    );
    expect(
      within(region).getByText('2 diferenças entre o seu teste local e o pack.'),
    ).toBeDefined();
    await user.click(
      within(region).getByRole('button', { name: 'Trazer quality.lodDistance para o pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('config_bring')[0]?.args.keys).toEqual(['quality.lodDistance']);
    });
    await user.click(
      within(region).getByRole('button', { name: 'Voltar ssao.enableSsao ao do pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('config_revert')[0]?.args.keys).toEqual(['ssao.enableSsao']);
    });
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('só no teste: Trazer para o pack e Marcar como pessoal (com confirmação)', async () => {
    const user = userEvent.setup();
    const { backend } = tested(`?origem=instancia&arquivo=${CREATE}`);
    await screen.findByText('Só no teste local.', undefined, { timeout: 10_000 });
    const band = bandOf('Só no teste local.');
    await user.click(within(band).getByRole('button', { name: 'Trazer para o pack' }));
    await waitFor(() => {
      expect(backend.callsOf('config_bring')[0]?.args).toMatchObject({ path: CREATE, keys: null });
    });

    await user.click(within(band).getByRole('button', { name: 'Marcar como pessoal' }));
    const ask = await screen.findByRole('alertdialog', {
      name: 'Marcar create-common.toml como pessoal?',
    });
    await user.click(within(ask).getByRole('button', { name: 'Marcar como pessoal' }));
    await waitFor(() => {
      expect(backend.callsOf('config_mark_personal')[0]?.args.path).toBe(CREATE);
    });
  });

  it('preferência pessoal: faixa própria e Deixar de ser pessoal…', async () => {
    const user = userEvent.setup();
    const { backend } = tested('?origem=instancia&arquivo=options.txt');
    await screen.findByText('Preferência pessoal.', undefined, { timeout: 10_000 });
    const band = bandOf('Preferência pessoal.');
    await user.click(within(band).getByRole('button', { name: 'Deixar de ser pessoal…' }));
    const ask = await screen.findByRole('alertdialog', {
      name: 'options.txt deixa de ser pessoal?',
    });
    await user.click(within(ask).getByRole('button', { name: 'Deixar de ser pessoal' }));
    await waitFor(() => {
      expect(backend.callsOf('config_unmark_personal')[0]?.args.path).toBe('options.txt');
    });
  });

  it('migração: o options.txt no pack é perguntado ao abrir o pack; nada sai sem escolha', async () => {
    const user = userEvent.setup();
    const { backend } = openConfigs('', {
      pack: { 'options.txt': entry('fov:70\n'), [CREATE]: entry(CREATE_TEXT) },
    });
    // Uma faixa abaixo do cabeçalho: não bloqueia o resto do pack.
    const dialog = await screen.findByRole(
      'region',
      { name: 'O options.txt agora fica só neste computador' },
      { timeout: 10_000 },
    );
    expect(backend.callsOf('config_keep_personal_out')).toHaveLength(0);
    expect(await axePage(document.body)).toHaveNoViolations();
    await user.click(within(dialog).getByRole('button', { name: 'Tirar do pack e guardar aqui' }));
    await waitFor(() => {
      expect(backend.callsOf('config_keep_personal_out')[0]?.args.paths).toEqual(['options.txt']);
    });
    await screen.findByText('1 arquivo saiu do pack e ficou guardado neste computador.');
  });

  it('"Voltar ao do pack" e "Manter no pack" que falham dizem o que aconteceu', async () => {
    const user = userEvent.setup();
    tested(`?origem=comparar&arquivo=${DH}`, {
      pack: { [DH]: entry(DH_PACK), 'options.txt': entry('fov:70\n') },
      placesFail: true,
    });
    await user.click(
      await screen.findByRole(
        'button',
        { name: 'Voltar ssao.enableSsao ao do pack' },
        { timeout: 10_000 },
      ),
    );
    await waitFor(() => {
      expect(screen.getAllByText(PLACES_ERROR)).toHaveLength(1);
    });
    await user.click(screen.getByRole('button', { name: 'Manter no pack' }));
    await waitFor(() => {
      expect(screen.getAllByText(PLACES_ERROR)).toHaveLength(2);
    });
    // A pergunta da migração continua, para tentar de novo.
    expect(screen.getByRole('button', { name: 'Manter no pack' })).toBeDefined();
  });

  describe('trocar de vista com alterações não salvas', () => {
    it('arquivo só do teste: o Comparar mostra o mesmo editor e não pergunta', async () => {
      const user = userEvent.setup();
      tested(`?origem=instancia&arquivo=${CREATE}`);
      await type('\nmeu = 1');
      await user.click(screen.getByRole('radio', { name: 'Comparar' }));
      await screen.findByText(/^Comparar só vale para configs/);
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect((await editorText()).textContent).toContain('meu = 1');

      // O pack não tem o arquivo: ali o editor não é o mesmo.
      await user.click(screen.getByRole('radio', { name: 'Do pack' }));
      await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
    });

    it('arquivo nos dois lados: o Comparar tira o editor da tela e pergunta', async () => {
      const user = userEvent.setup();
      tested(`?origem=instancia&arquivo=${DH}`);
      await type('\nmeu = 1');
      await user.click(screen.getByRole('radio', { name: 'Comparar' }));
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Continuar editando' }));
      expect((await editorText()).textContent).toContain('meu = 1');

      await user.click(screen.getByRole('radio', { name: 'Comparar' }));
      const again = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(again).getByRole('button', { name: 'Descartar alterações' }));
      await screen.findByRole('region', { name: 'Comparar o teste local com o pack' });
      expect(screen.queryByRole('textbox', { name: /^Conteúdo de / })).toBeNull();
    });
  });

  describe('o arquivo aberto em Do pack vira pessoal', () => {
    it('marcado pelos Detalhes, com cópia no teste: abre no teste local', async () => {
      const user = userEvent.setup();
      const { backend } = tested(`?origem=pack&arquivo=${DH}`);
      await markFromDetails(user);
      await screen.findByText('Preferência pessoal.');
      expect(
        screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked'),
      ).toBe('true');
      expect((await editorText()).textContent).toContain('lodDistance = 128');
      expect(backend.callsOf('config_read').at(-1)?.args.origin).toBe('instance');
      expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
    });

    it('marcado pelos Detalhes, só no pack: volta para a lista, sem arquivo aberto', async () => {
      const user = userEvent.setup();
      openConfigs(`?origem=pack&arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
      });
      await editorText();
      await markFromDetails(user);
      await screen.findByText('Escolha um arquivo');
      expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
      expect(screen.queryByRole('complementary', { name: 'Detalhes' })).toBeNull();
    });

    it('com alterações não salvas, Marcar como pessoal espera salvar', async () => {
      const user = userEvent.setup();
      tested(`?origem=pack&arquivo=${DH}`);
      await type('\nmeu = 1');
      const details = await openDetails(user);
      const mark = within(details).getByRole('button', { name: 'Marcar como pessoal' });
      await waitFor(() => {
        expect(mark.getAttribute('aria-disabled')).toBe('true');
      });
      await user.hover(mark);
      expect(
        (await screen.findAllByText('Salve as alterações antes de marcar como pessoal.')).length,
      ).toBeGreaterThan(0);
      await user.click(mark);
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });

    it('tirado do pack pela faixa: explica e leva ao teste local; axe', async () => {
      const user = userEvent.setup();
      openConfigs('?origem=pack&arquivo=options.txt', {
        pack: { 'options.txt': entry('fov:70\n') },
        instance: { 'options.txt': entry('fov:90\n') },
      });
      await editorText();
      await user.click(screen.getByRole('button', { name: 'Tirar do pack e guardar aqui' }));
      await screen.findByText('options.txt não está no pack');
      expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
      expect(await axePage(document.body)).toHaveNoViolations();
      const main = document.querySelector<HTMLElement>('.cfgx__main');
      if (!main) throw new Error('sem a coluna do meio');
      await user.click(within(main).getByRole('button', { name: 'Ver no teste local' }));
      expect((await editorText()).textContent).toContain('fov:90');
    });
  });

  describe('app-configs-versoes-7: a pessoal que só tem a cópia guardada', () => {
    const personalTree = () => screen.findByRole('tree', { name: 'Preferências pessoais' });

    it('antes do primeiro teste, aparece em Do pack e dali deixa de ser pessoal; axe', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs(`?origem=pack&arquivo=${CREATE}`, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/outro.toml': entry('b = 1\n') },
      });
      await editorText();
      expect(screen.queryByText('Só neste computador')).toBeNull();
      await markFromDetails(user);

      const item = within(await personalTree()).getByRole('treeitem', {
        name: /create-common\.toml/,
      });
      expect(within(item).getByText('Preferência pessoal: só neste computador')).toBeDefined();
      expect(screen.getByText('Só neste computador')).toBeDefined();
      const reads = backend.callsOf('config_read').length;
      await user.click(item);
      await screen.findByText('create-common.toml está guardado neste computador');
      // Não há de onde ler o arquivo: nem erro, nem tentativa.
      expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
      expect(backend.callsOf('config_read')).toHaveLength(reads);
      expect(await axePage(document.body)).toHaveNoViolations();

      const main = document.querySelector<HTMLElement>('.cfgx__main');
      if (!main) throw new Error('sem a coluna do meio');
      await user.click(within(main).getByRole('button', { name: 'Deixar de ser pessoal…' }));
      const ask = await screen.findByRole('alertdialog');
      expect(within(ask).getByText(/^A cópia guardada vai para o teste local/)).toBeDefined();
      await user.click(within(ask).getByRole('button', { name: 'Deixar de ser pessoal' }));

      // Fica no teste local, de onde dá para trazer de volta para o pack.
      await screen.findByText('Só no teste local.');
      expect(
        screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked'),
      ).toBe('true');
      expect((await editorText()).textContent).toContain('maxRotationSpeed = 256');
      expect(
        within(bandOf('Só no teste local.')).getByRole('button', { name: 'Trazer para o pack' }),
      ).toBeDefined();
    });

    it('com teste local, só o teste e o Comparar a mostram, com a mesma explicação', async () => {
      const user = userEvent.setup();
      tested('?origem=pack', { stored: { 'config/hud.toml': entry('x = 1\n') } });
      await screen.findByRole('tree', { name: 'Configs que estão no pack' }, { timeout: 10_000 });
      expect(screen.queryByRole('tree', { name: 'Preferências pessoais' })).toBeNull();
      await user.click(screen.getByRole('radio', { name: 'Do teste local' }));
      await user.click(within(await personalTree()).getByRole('treeitem', { name: /hud\.toml/ }));
      await screen.findByText('hud.toml está guardado neste computador');
      await user.click(screen.getByRole('radio', { name: 'Comparar' }));
      await screen.findByText('hud.toml está guardado neste computador');
      expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
    });
  });

  describe('voltar para a janela com Alt+Tab', () => {
    /** Só o `focus` da janela: ela nunca ficou escondida, então não há `visibilitychange`. */
    const comeBack = () => {
      act(() => {
        window.dispatchEvent(new Event('focus'));
      });
    };

    // O vigia não cobre os scripts da instância de teste: só a volta à janela os relê.
    const SCRIPT = 'kubejs/server_scripts/receitas.js';
    const openScript = () =>
      openConfigs(`?origem=instancia&arquivo=${SCRIPT}`, {
        instance: { [SCRIPT]: entry('// antes\n') },
      });

    it('mostra o arquivo que mudou por fora, sem reler a lista inteira', async () => {
      const { backend, disks } = openScript();
      await screen.findByText('// antes', {}, { timeout: 10_000 });
      const lists = backend.callsOf('config_overview').length;

      disks.instance = { [SCRIPT]: entry('// depois\n') };
      comeBack();

      await waitFor(async () => {
        expect((await editorText()).textContent).toContain('// depois');
      });
      expect(backend.callsOf('config_overview')).toHaveLength(lists);
    });

    it('com texto não salvo, avisa que o arquivo mudou e não perde o texto', async () => {
      const { disks } = openScript();
      await type('// meu');

      disks.instance = { [SCRIPT]: entry('// depois\n') };
      comeBack();

      await screen.findByText('Este arquivo foi alterado fora do Warden.');
      expect((await editorText()).textContent).toContain('// meu');
    });

    it('atualiza a comparação aberta entre o teste e o pack', async () => {
      const differences = { [DH]: DH_KEYS };
      tested(`?origem=comparar&arquivo=${DH}`, { differences });
      await screen.findByText(
        '2 diferenças entre o seu teste local e o pack.',
        {},
        { timeout: 10_000 },
      );

      differences[DH] = DH_KEYS.slice(0, 1);
      comeBack();

      await screen.findByText('1 diferença entre o seu teste local e o pack.');
    });
  });

  it('Comparar sem leitura por chave: marca as linhas e não compara de novo ao trazer', async () => {
    const user = userEvent.setup();
    const file: PlacedConfig = {
      path: 'config/lista.txt',
      place: 'pack',
      inPack: true,
      inTest: true,
      size: 6,
      modifiedAtMs: null,
      binary: false,
      differs: true,
      differences: 1,
      byKey: false,
      bringable: true,
      removable: true,
      packOnly: false,
    };
    const comparison: ConfigComparison = {
      path: file.path,
      byKey: false,
      keys: [],
      lines: 1,
      packText: 'a\nb\nc\n',
      testText: 'a\nB\nc\n',
    };
    function Compare() {
      const [busy, setBusy] = useState<string | null>(null);
      const actions: PlaceActions = {
        bring: setBusy,
        bringMany: () => undefined,
        takeOut: () => undefined,
        revert: setBusy,
        busy,
        markPersonal: () => undefined,
        unmarkPersonal: () => undefined,
        dialogs: null,
      };
      return <CompareView file={file} comparison={comparison} actions={actions} />;
    }
    renderWithProviders(<Compare />);
    const marked = () => [...document.querySelectorAll('.is-diff')].map((line) => line.textContent);
    expect(marked()).toEqual(['2B\n', '2b\n']);
    vi.mocked(diffLines).mockClear();
    const bring = screen.getByRole('button', { name: 'Trazer para o pack' });
    await user.click(bring);
    expect(screen.getByRole('button', { name: 'Voltar ao do pack' })).toHaveProperty(
      'disabled',
      true,
    );
    expect(marked()).toEqual(['2B\n', '2b\n']);
    expect(diffLines).not.toHaveBeenCalled();
  });

  it('Comparar de um arquivo que ficou igual não mostra as diferenças de antes', async () => {
    const user = userEvent.setup();
    const differences: Record<string, KeyDifference[]> = { [DH]: DH_KEYS };
    const { backend, changedOutside } = tested(`?origem=comparar&arquivo=${DH}`, { differences });
    const bring = { name: 'Trazer quality.lodDistance para o pack' };
    await screen.findByRole('button', bring, { timeout: 10_000 });
    await user.click(screen.getByRole('treeitem', { name: /create-common/ }));
    await editorText();

    // Os dois lados ficam iguais enquanto outro arquivo está aberto.
    Reflect.deleteProperty(differences, DH);
    const before = backend.callsOf('config_overview').length;
    await changedOutside();
    await waitFor(() => {
      expect(backend.callsOf('config_overview').length).toBeGreaterThan(before);
    });
    await waitFor(() => {
      expect(screen.getByRole('treeitem', { name: /DistantHorizons/ }).textContent).not.toContain(
        'chaves diferentes',
      );
    });
    await user.click(screen.getByRole('treeitem', { name: /DistantHorizons/ }));
    await screen.findByText('Nada para trazer.');
    expect(screen.queryByRole('button', bring)).toBeNull();
    expect(screen.queryByText('quality.lodDistance')).toBeNull();
  });

  describe('o menu da árvore: trazer para o pack e tirar do pack (dono-2612-8, CA-T12-16)', () => {
    const PACK_TREE = 'Configs que estão no pack';
    const TEST_TREE = 'Configs que estão só no teste';
    const CRASH = 'config/crash_assistant/config.toml';
    const WORLD = 'config/mundo.toml';

    const row = (tree: string, name: RegExp) =>
      within(screen.getByRole('tree', { name: tree })).getByRole('treeitem', { name });
    const more = (item: HTMLElement) =>
      within(item).getByRole('button', { name: /^Mais ações para / });
    const ready = () => screen.findByRole('tree', { name: PACK_TREE }, { timeout: 10_000 });
    const items = async () =>
      within(await screen.findByRole('menu'))
        .getAllByRole('menuitem')
        .map((item) => item.textContent);
    /** Abre o ⋯ da linha, escolhe a ação e devolve a confirmação. */
    const ask = async (user: User, button: HTMLElement, action: string) => {
      await user.click(button);
      await user.click(await screen.findByRole('menuitem', { name: action }));
      return screen.findByRole('alertdialog');
    };
    const noDialog = () =>
      waitFor(() => {
        expect(screen.queryByRole('alertdialog')).toBeNull();
      });
    // Só os avisos à vista: o texto também passa, por um instante, pela região que o leitor de
    // tela lê.
    const toasts = (pattern: RegExp) =>
      [...document.querySelectorAll('.toast')].filter((toast) => pattern.test(toast.textContent));

    it('cada linha oferece só as ações que valem para ela; axe', async () => {
      const user = userEvent.setup();
      tested();
      await ready();
      const lines: [HTMLElement, string[]][] = [
        [row(PACK_TREE, /DistantHorizons/), ['Tirar do pack…', 'Marcar como pessoal']],
        [row(PACK_TREE, /^config 2/), ['Tirar a pasta do pack…']],
        [row(TEST_TREE, /create-common/), ['Trazer para o pack', 'Marcar como pessoal']],
        [row(TEST_TREE, /^config 1/), ['Trazer a pasta para o pack…']],
        [row('Preferências pessoais', /Opções do jogo/), ['Deixar de ser pessoal…']],
      ];
      for (const [line, actions] of lines) {
        await user.click(more(line));
        expect(await items()).toEqual(actions);
        expect(more(line).getAttribute('aria-expanded')).toBe('true');
        // Clicar de novo no ⋯ fecha.
        await user.click(more(line));
        await waitFor(() => {
          expect(screen.queryByRole('menu')).toBeNull();
        });
        // O clique direito abre o mesmo menu.
        await user.pointer({ target: line, keys: '[MouseRight]' });
        expect(await items()).toEqual(actions);
        await user.keyboard('{Escape}');
      }
      // O ⋯ não abre o arquivo nem recolhe a pasta.
      expect(screen.getByText('Escolha um arquivo')).toBeDefined();
      expect(row(PACK_TREE, /^config 2/).getAttribute('aria-expanded')).toBe('true');

      await user.click(screen.getByRole('button', { name: 'Mais ações para Só no teste' }));
      expect(await items()).toEqual(['Trazer todas para o pack…']);
      // O menu fica num portal, fora das regiões da página (como todo menu): axe no menu.
      expect(await axeComponent(screen.getByRole('menu'))).toHaveNoViolations();
      // Os outros dois grupos não têm ações de grupo.
      expect(screen.queryByRole('button', { name: 'Mais ações para No pack' })).toBeNull();
    });

    it('pelo teclado: Shift+F10 abre, Esc devolve o foco à linha e Enter escolhe', async () => {
      const user = userEvent.setup();
      const { backend } = tested();
      await ready();
      const line = row(TEST_TREE, /create-common/);
      line.focus();
      await user.keyboard('{Shift>}{F10}{/Shift}');
      const menu = await screen.findByRole('menu', { name: /create-common\.toml/ });
      await waitFor(() => {
        expect(menu.contains(document.activeElement)).toBe(true);
      });
      await user.keyboard('{Escape}');
      await waitFor(() => {
        expect(document.activeElement).toBe(line);
      });
      expect(screen.queryByRole('menu')).toBeNull();

      await user.keyboard('{ContextMenu}');
      const first = await screen.findByRole('menuitem', { name: 'Trazer para o pack' });
      first.focus();
      await user.keyboard('{Enter}');
      await screen.findByText('create-common.toml foi para o pack.');
      expect(backend.callsOf('config_bring')[0]?.args).toMatchObject({ path: CREATE, keys: null });
    });

    it('Enter e Espaço na linha continuam abrindo o arquivo e a pasta', async () => {
      const user = userEvent.setup();
      tested();
      await ready();
      const folder = row(PACK_TREE, /crash_assistant/);
      folder.focus();
      await user.keyboard('{Enter}');
      row(PACK_TREE, /^config\.toml/).focus();
      await user.keyboard(' ');
      await screen.findByRole('textbox', { name: `Conteúdo de ${CRASH}` });
    });

    it('Tirar do pack: Cancelar não muda nada; confirmar tira, com um aviso só', async () => {
      const user = userEvent.setup();
      const { backend } = tested();
      await ready();
      let dialog = await ask(user, more(row(PACK_TREE, /DistantHorizons/)), 'Tirar do pack…');
      expect(
        within(dialog).getByText(
          'Os jogadores deixam de receber este arquivo na próxima versão. Ele continua no seu teste local. Onde o teste está diferente do pack, fica a versão do teste.',
        ),
      ).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
      await noDialog();
      expect(backend.callsOf('config_take_out')).toHaveLength(0);
      // O foco volta para o ⋯ da linha, e dali as setas continuam andando pela árvore.
      await waitFor(() => {
        expect(document.activeElement).toBe(more(row(PACK_TREE, /DistantHorizons/)));
      });
      await user.keyboard('{ArrowUp}{ArrowDown}');
      expect(document.activeElement).toBe(row(PACK_TREE, /DistantHorizons/));

      dialog = await ask(user, more(row(PACK_TREE, /DistantHorizons/)), 'Tirar do pack…');
      await user.click(within(dialog).getByRole('button', { name: 'Tirar do pack' }));
      await noDialog();
      expect(backend.callsOf('config_take_out').map((call) => call.args)).toEqual([
        expect.objectContaining({ paths: [DH], deleteWithoutTest: false }),
      ]);
      await waitFor(() => {
        expect(row(TEST_TREE, /DistantHorizons/)).toBeDefined();
      });
      expect(toasts(/saiu do pack/)).toHaveLength(1);
      expect(backend.callsOf('config_kept_in_versions')).toHaveLength(0);
    });

    it('Tirar a pasta e trazê-la de volta: um pedido só, com os arquivos dela', async () => {
      const user = userEvent.setup();
      const { backend } = tested();
      await ready();
      let dialog = await ask(user, more(row(PACK_TREE, /^config 2/)), 'Tirar a pasta do pack…');
      expect(within(dialog).getByText('Tirar 2 arquivos de config do pack?')).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Tirar do pack' }));
      await screen.findByText('2 arquivos saíram do pack e continuam no teste local.');
      const [taken, ...others] = backend.callsOf('config_take_out');
      expect(others).toEqual([]);
      expect([...(taken?.args.paths as string[])].sort()).toEqual([CRASH, DH].sort());

      await waitFor(() => {
        expect(row(TEST_TREE, /crash_assistant/)).toBeDefined();
      });
      dialog = await ask(
        user,
        more(row(TEST_TREE, /crash_assistant/)),
        'Trazer a pasta para o pack…',
      );
      expect(
        within(dialog).getByText('Trazer 1 arquivo de config/crash_assistant para o pack?'),
      ).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Trazer para o pack' }));
      await screen.findByText('1 arquivo foi para o pack.');
      expect(backend.callsOf('config_bring_many').map((call) => call.args)).toEqual([
        expect.objectContaining({ paths: [CRASH] }),
      ]);
    });

    it('Trazer todas: as que o pack não leva ficam de fora e a confirmação diz', async () => {
      const user = userEvent.setup();
      const { backend, disks } = tested('', { notBringable: [WORLD] });
      disks.instance = { ...disks.instance, [WORLD]: entry('a = 1\n') };
      await ready();
      await user.click(screen.getByRole('button', { name: 'Reler os arquivos' }));
      const world = await screen.findByRole('treeitem', { name: /mundo\.toml/ });
      await user.click(more(world));
      expect(await items()).toEqual(['Marcar como pessoal']);
      await user.keyboard('{Escape}');

      const group = screen.getByRole('button', { name: 'Mais ações para Só no teste' });
      let dialog = await ask(user, group, 'Trazer todas para o pack…');
      expect(within(dialog).getByText('Trazer 1 config só do teste para o pack?')).toBeDefined();
      expect(within(dialog).getByText(/1 fica só no teste/)).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
      await noDialog();
      expect(backend.callsOf('config_bring_many')).toHaveLength(0);

      dialog = await ask(user, group, 'Trazer todas para o pack…');
      await user.click(within(dialog).getByRole('button', { name: 'Trazer para o pack' }));
      await screen.findByText('1 arquivo foi para o pack.');
      expect(backend.callsOf('config_bring_many').map((call) => call.args)).toEqual([
        expect.objectContaining({ paths: [CREATE] }),
      ]);
      // Só sobrou o que o pack não leva: o grupo e a pasta não têm o que trazer.
      await waitFor(() => {
        expect(screen.queryByRole('button', { name: 'Mais ações para Só no teste' })).toBeNull();
      });
      expect(
        within(row(TEST_TREE, /^config 1/)).queryByRole('button', { name: /Mais ações/ }),
      ).toBeNull();
    });

    it('o lote que falha mostra o erro na confirmação, e nada sai da lista', async () => {
      const user = userEvent.setup();
      tested('', { placesFail: true });
      await ready();
      const dialog = await ask(user, more(row(PACK_TREE, /^config 2/)), 'Tirar a pasta do pack…');
      await user.click(within(dialog).getByRole('button', { name: 'Tirar do pack' }));
      expect(await within(dialog).findByText(PLACES_ERROR)).toBeDefined();
      expect(toasts(/do pack e continua/)).toHaveLength(0);
      await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
      await noDialog();
      expect(row(PACK_TREE, /DistantHorizons/)).toBeDefined();
    });

    it('sem teste local: diz se volta pelo Histórico e, se não volta, "Apagar do pack"', async () => {
      const user = userEvent.setup();
      const { backend } = openConfigs('', {
        pack: { [CREATE]: entry(CREATE_TEXT), [DH]: entry(DH_PACK) },
        kept: [DH],
      });
      await ready();
      let dialog = await ask(user, more(row(PACK_TREE, /DistantHorizons/)), 'Tirar do pack…');
      expect(within(dialog).getByText(/Dá para recuperar pelo Histórico/)).toBeDefined();
      expect(within(dialog).getByRole('button', { name: 'Tirar do pack' })).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
      await noDialog();

      dialog = await ask(user, more(row(PACK_TREE, /create-common/)), 'Tirar do pack…');
      expect(within(dialog).getByText(/não vai dar para recuperar/)).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Apagar do pack' }));
      await screen.findByText('1 arquivo foi apagado do pack.');
      expect(backend.callsOf('config_take_out').map((call) => call.args)).toEqual([
        expect.objectContaining({ paths: [CREATE], deleteWithoutTest: true }),
      ]);
    });

    it('o que o app não mostraria no teste não oferece Tirar do pack nem Marcar como pessoal', async () => {
      const user = userEvent.setup();
      tested('?origem=pack&arquivo=servers.dat', {
        pack: {
          [DH]: entry(DH_PACK),
          'servers.dat': entry('x'),
          'openloader/a.json': entry('{}\n'),
        },
      });
      await ready();
      // Nem Marcar como pessoal (pa-29): sem nenhuma ação, a linha não tem o ⋯ nem o menu.
      for (const name of [/servers\.dat/, /^openloader 1/]) {
        const line = row(PACK_TREE, name);
        expect(within(line).queryByRole('button', { name: /Mais ações/ })).toBeNull();
        await user.pointer({ target: line, keys: '[MouseRight]' });
        expect(screen.queryByRole('menu')).toBeNull();
      }
      const details = await openDetails(user);
      expect(within(details).queryByRole('button', { name: 'Marcar como pessoal' })).toBeNull();
      expect(within(details).queryByRole('heading', { name: 'Mais ações' })).toBeNull();
      // Nem os Detalhes nem a faixa do editor.
      expect(bandOf('Config do pack.')).toBeDefined();
      expect(screen.queryByRole('button', { name: 'Tirar do pack…' })).toBeNull();
    });

    it('com alterações não salvas, tirar do pack espera salvar, no arquivo e na pasta', async () => {
      const user = userEvent.setup();
      const { backend } = tested(`?origem=pack&arquivo=${DH}`);
      await screen.findByRole('textbox', { name: /^Conteúdo de / }, { timeout: 10_000 });
      await type('# meu');
      const reason = 'Salve as alterações de DistantHorizons.toml antes de tirar do pack.';
      for (const [name, action] of [
        [/DistantHorizons/, 'Tirar do pack…'],
        [/^config 2/, 'Tirar a pasta do pack…'],
      ] as const) {
        await user.click(more(row(PACK_TREE, name)));
        const item = await screen.findByRole('menuitem', { name: new RegExp(action) });
        expect(item.getAttribute('aria-disabled')).toBe('true');
        expect(within(item).getByText(reason)).toBeDefined();
        await user.keyboard('{Escape}');
      }
      expect(backend.callsOf('config_take_out')).toHaveLength(0);
    });

    it('pelos Detalhes e pela faixa do editor: o arquivo aberto passa para o teste local', async () => {
      const user = userEvent.setup();
      const { backend } = tested(`?origem=pack&arquivo=${DH}`);
      const details = await openDetails(user);
      expect(within(details).getByRole('button', { name: 'Tirar do pack…' })).toBeDefined();
      const band = bandOf('Config do pack.');
      await user.click(within(band).getByRole('button', { name: 'Tirar do pack…' }));
      const dialog = await screen.findByRole('alertdialog');
      await user.click(within(dialog).getByRole('button', { name: 'Tirar do pack' }));
      await screen.findByText('DistantHorizons.toml saiu do pack e continua no teste local.');
      await screen.findByText('Só no teste local.');
      expect(
        screen.getByRole('radio', { name: 'Do teste local' }).getAttribute('aria-checked'),
      ).toBe('true');
      expect(backend.callsOf('config_take_out')).toHaveLength(1);
    });
  });

  describe('pa-29: o arquivo que só a lista do pack mostra, marcado numa versão anterior', () => {
    const TITLE = 'servers.dat está guardado neste computador';
    const TEXT = /O Warden não mostra este arquivo aqui enquanto ele for pessoal\.$/;

    it.each([
      { caso: 'com a cópia no teste local', instance: { [CREATE]: entry('a = 1\n') }, copia: true },
      {
        caso: 'com teste local sem a cópia',
        instance: { [CREATE]: entry('a = 1\n') },
        copia: false,
      },
      { caso: 'sem teste local', instance: null, copia: false },
    ])(
      '$caso: explica, sem abrir o editor, e deixar de ser pessoal o devolve ao pack',
      async (c) => {
        const user = userEvent.setup();
        const servers = entry('servidores');
        const instance = c.copia ? { ...c.instance, 'servers.dat': servers } : c.instance;
        const { backend } = openConfigs('', {
          pack: { [DH]: entry(DH_PACK) },
          instance,
          stored: { 'servers.dat': servers },
          readOnly: { 'servers.dat': 'binary' },
        });
        const personalTree = await screen.findByRole(
          'tree',
          { name: 'Preferências pessoais' },
          { timeout: 10_000 },
        );
        await user.click(within(personalTree).getByRole('treeitem', { name: /servers\.dat/ }));
        await screen.findByText(TITLE);
        expect(screen.getByText(TEXT)).toBeDefined();
        expect(screen.queryByText(/^Não foi possível abrir/)).toBeNull();
        expect(backend.callsOf('config_read')).toHaveLength(0);

        const main = document.querySelector<HTMLElement>('.cfgx__main');
        if (!main) throw new Error('sem a coluna do meio');
        await user.click(within(main).getByRole('button', { name: 'Deixar de ser pessoal…' }));
        const ask = await screen.findByRole('alertdialog');
        expect(
          within(ask).getByText(
            'O arquivo volta a ser do pack: os jogadores o recebem na próxima versão.',
          ),
        ).toBeDefined();
        await user.click(within(ask).getByRole('button', { name: 'Deixar de ser pessoal' }));

        // De volta ao grupo do pack, e a mesma vista continua, com o arquivo aberto.
        const packTree = await screen.findByRole('tree', { name: 'Configs que estão no pack' });
        await within(packTree).findByRole('treeitem', { name: /servers\.dat/ });
        expect(await screen.findAllByText(/^Arquivo binário/)).not.toHaveLength(0);
        const view = instance ? 'Do teste local' : 'Do pack';
        expect(screen.getByRole('radio', { name: view }).getAttribute('aria-checked')).toBe('true');
      },
    );
  });
});
