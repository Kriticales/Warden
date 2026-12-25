/**
 * Formulário de configs (SPEC T12, parte P1; C-04) no app inteiro, com o editor da C-02:
 *
 * - alternância Formulário/Texto, lembrada entre arquivos; axe nos dois modos;
 * - campos com rótulo do jar e a chave real ao lado, faixa, padrão e "deduzido" (CA-T12-08);
 * - CA-T12-02 pela interface: mudar um valor muda uma linha e grava pelo Salvar de sempre;
 * - número fora da faixa ou inválido fica no campo e não é aplicado;
 * - o que ainda está sendo digitado num campo conta como alteração: Ctrl+S, Salvar, a troca de
 *   modo e a saída do arquivo aplicam antes; valor que não serve segura a gravação;
 * - liga/desliga, opção e cor valem na hora, e salvar depois não volta ao valor antigo;
 * - arrastar no seletor de cor aplica só a cor final;
 * - digitar no texto não guarda cópias do arquivo no cache das consultas desligadas;
 * - queda para o texto com o motivo (arquivo só texto e edição não confirmada; ADR-0054);
 * - "Editar este trecho como texto";
 * - "Não substituir se o jogador já tiver" e "Copiar para defaultconfigs/", que atualizam
 *   todas as telas que mostram o pack.
 */
import { EditorView } from '@codemirror/view';
import { createMemoryHistory } from '@tanstack/react-router';
import { mockWindows } from '@tauri-apps/api/mocks';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';

import { App, createQueryClient } from '../../../app/App';
import type {
  ConfigContent,
  ConfigField,
  ConfigForm,
  CopyOutcome,
  FormEdit,
  FormItem,
  PreserveState,
} from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { ipcError } from '../../../test/backend';
import { makeAppError } from '../../../test/factories';
import { editorBackend, overviewFromTree } from '../../pack-editor/testing';
import { makeSettings } from '../../settings/testing';
import { setEditorMode } from './model';

const CREATE = 'config/create-common.toml';
const CREATE_TEXT =
  '#Velocidade\n# Default: 256\n# Range: 64 ~ 1024\n[kinetics]\nmaxRotationSpeed = 256\nenabled = true\n';

function field(
  partial: Partial<ConfigField> & Pick<ConfigField, 'key' | 'value' | 'control'>,
): FormItem {
  return {
    kind: 'field',
    path: partial.key.split('.'),
    line: 1,
    confidence: 'high',
    description: null,
    range: null,
    default: null,
    defaultState: 'unknown',
    outOfRange: false,
    label: null,
    ...partial,
  };
}

/** O formulário que o Rust montaria para o texto (só o que os testes olham). */
function formOf(text: string): ConfigForm {
  const speed = /maxRotationSpeed = (.*)/.exec(text)?.[1] ?? '256';
  const enabled = /enabled = (.*)/.exec(text)?.[1] ?? 'true';
  return {
    availability: { kind: 'ready' },
    items: [
      { kind: 'section', path: ['kinetics'], key: 'kinetics', line: 4, description: null },
      field({
        key: 'kinetics.maxRotationSpeed',
        line: 5,
        value: { type: 'integer', value: speed },
        control: { type: 'number', integer: true, min: 64, max: 1024 },
        description: 'Velocidade',
        range: { min: 64, max: 1024, text: '64 ~ 1024', inferred: false },
        default: { value: '256', inferred: false, source: 'specComment' },
        defaultState: speed === '256' ? 'same' : 'changed',
        label: {
          text: 'Velocidade máxima de rotação',
          tooltip: null,
          translationKey: 'create.configuration.maxRotationSpeed',
          locale: 'ptBr',
        },
      }),
      field({
        key: 'kinetics.enabled',
        line: 6,
        value: { type: 'bool', value: enabled === 'true' },
        control: { type: 'toggle' },
        description: 'Liga. Defaults to true.',
        default: { value: 'true', inferred: true, source: 'commentPhrase' },
      }),
      {
        kind: 'snippet',
        path: ['kinetics', 'lista'],
        key: 'kinetics.lista',
        line: 3,
        reason: 'listOfObjects',
      },
      ...looksOf(text),
    ],
  };
}

/** Uma opção e uma cor, só quando o texto as tem. */
const LOOKS_TEXT = `${CREATE_TEXT}mode = fast\ntint = #ff0000\n`;

function looksOf(text: string): FormItem[] {
  const mode = /^mode = (.*)$/m.exec(text)?.[1];
  const tint = /^tint = (.*)$/m.exec(text)?.[1];
  if (mode === undefined || tint === undefined) return [];
  return [
    field({
      key: 'kinetics.mode',
      line: 7,
      value: { type: 'string', value: mode },
      control: { type: 'options', values: ['fast', 'fancy'] },
    }),
    field({
      key: 'kinetics.tint',
      line: 8,
      value: { type: 'string', value: tint },
      control: { type: 'color' },
    }),
  ];
}

const SNIPPETS = 'config/trechos.properties';

/** Valores que o formulário não regrava sem mudar o jeito do arquivo: só no texto. */
const SNIPPETS_FORM: ConfigForm = {
  availability: { kind: 'ready' },
  items: [
    field({ key: 'a', value: { type: 'string', value: '1' }, control: { type: 'text' } }),
    { kind: 'snippet', path: ['longa'], key: 'longa', line: 2, reason: 'multilineValue' },
    { kind: 'snippet', path: ['sozinha'], key: 'sozinha', line: 4, reason: 'keyWithoutValue' },
    { kind: 'snippet', path: ['lista'], key: 'lista', line: 5, reason: 'listLayout' },
    field({
      key: 'vazios',
      line: 6,
      value: { type: 'list', value: [''] },
      control: { type: 'list', item: 'text' },
    }),
  ],
};

const LISTS = 'config/listas.cfg';
const LISTS_TEXT = 'nomes = a,b\ndepois = x\n';

/** Uma lista com um item por linha, como no `.cfg` do Forge: cada item desloca o que vem depois. */
function listsFormOf(text: string): ConfigForm {
  const names = (/^nomes = (.*)$/m.exec(text)?.[1] ?? '').split(',');
  return {
    availability: { kind: 'ready' },
    items: [
      { kind: 'section', path: ['geral'], key: 'geral', line: 1, description: null },
      field({
        key: 'nomes',
        line: 2,
        value: { type: 'list', value: names },
        control: { type: 'list', item: 'text' },
      }),
      field({
        key: 'depois',
        line: 4 + names.length,
        value: { type: 'string', value: /^depois = (.*)$/m.exec(text)?.[1] ?? '' },
        control: { type: 'text' },
      }),
      {
        kind: 'snippet',
        path: ['fim'],
        key: 'fim',
        line: 5 + names.length,
        reason: 'listOfObjects',
      },
    ],
  };
}

/** Troca o valor da linha `chave = …`, como o Rust (só o valor muda). */
function applyEdits(text: string, edits: FormEdit[]): string {
  let out = text;
  for (const edit of edits) {
    const key = String(edit.path[edit.path.length - 1]);
    const value =
      edit.value.type === 'list' ? edit.value.value.join(',') : String(edit.value.value);
    out = out.replace(new RegExp(`^(${key} = ).*$`, 'm'), `$1${value}`);
  }
  return out;
}

type Disk = Record<string, { text: string; hash: string }>;

interface Options {
  pack: Disk;
  /** `config_form_apply` falha (edição não confirmada). */
  applyFails?: boolean;
  preserve?: PreserveState;
  copy?: CopyOutcome[];
  /** Mostrar as diferenças antes de gravar (padrão: sim). */
  diff?: boolean;
}

let counter = 0;
function entry(text: string) {
  counter += 1;
  return { text, hash: `h${String(counter)}` };
}

function open(path: string, options: Options) {
  const disk = options.pack;
  const preserve = { ...(options.preserve ?? { inIndex: true, preserve: false }) };
  const copies = [...(options.copy ?? [])];
  const tree = () => ({
    available: true,
    files: Object.keys(disk).map((file) => ({
      path: file,
      size: 10,
      modifiedAtMs: 1,
      binary: false,
    })),
    truncated: false,
  });
  const { backend, url } = editorBackend({
    pack: { loader: 'neoforge', minecraft: '1.21.1' },
    handlers: {
      settings_get: () => makeSettings({ configDiffBeforeSave: options.diff ?? true }),
      // O dono escolheu "Manter no pack" para o options.txt (ADR-0067): ele não é pessoal aqui.
      config_overview: (args) => overviewFromTree(tree, args.packId, []),
      config_tree: () => ({
        available: true,
        files: Object.keys(disk).map((file) => ({
          path: file,
          size: 10,
          modifiedAtMs: 1,
          binary: false,
        })),
        truncated: false,
      }),
      config_read: (args) => {
        const file = disk[args.path as string];
        if (!file) return ipcError(makeAppError({ domain: 'project', code: 'CONFIG_NOT_FOUND' }));
        return {
          path: args.path as string,
          text: file.text,
          hash: file.hash,
          size: file.text.length,
          lineEnding: 'lf',
          readOnly: null,
          modifiedAtMs: 1,
        } satisfies ConfigContent;
      },
      config_write: (args) => {
        const file = disk[args.path as string];
        if (!file || file.hash !== args.expectedHash) {
          return ipcError(makeAppError({ domain: 'project', code: 'FILE_CHANGED_ON_DISK' }));
        }
        disk[args.path as string] = entry(args.text as string);
        return { hash: disk[args.path as string]?.hash, size: 1, changed: true };
      },
      config_form: (args) => {
        const file = String(args.path);
        if (file.endsWith('.properties')) return SNIPPETS_FORM;
        if (file === LISTS) return listsFormOf(args.text as string);
        if (file.endsWith('.yml')) {
          return {
            availability: { kind: 'textOnly', reason: { code: 'unsupportedFormat' } },
            items: [],
          };
        }
        return formOf(args.text as string);
      },
      config_form_apply: (args) => {
        if (options.applyFails) {
          return ipcError(
            makeAppError(
              { domain: 'configs', code: 'EDIT_NOT_CONFIRMED' },
              { detail: 'releitura' },
            ),
          );
        }
        return applyEdits(args.text as string, args.edits as FormEdit[]);
      },
      config_preserve: () => ({ ...preserve }),
      config_set_preserve: (args) => {
        preserve.preserve = Boolean(args.preserve);
        return true;
      },
      config_copy_to_defaultconfigs: (args) => {
        const outcome = copies.shift() ?? {
          kind: 'copied',
          target: 'defaultconfigs/x-server.toml',
        };
        if (outcome.kind === 'copied') {
          disk[outcome.target] = entry(disk[args.path as string]?.text ?? '');
        }
        return outcome;
      },
    },
  });
  const queryClient = createQueryClient();
  render(
    <App
      history={createMemoryHistory({ initialEntries: [`${url}/configs?arquivo=${path}`] })}
      queryClient={queryClient}
    />,
  );
  return { backend, disk, queryClient };
}

async function toForm(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('radio', { name: 'Formulário' }));
  return screen.findByRole('group', { name: /^Campos de / });
}

beforeEach(() => {
  setEditorMode('text');
});

describe('Formulário de configs (T12, C-04)', () => {
  it('digitar no Texto não guarda o arquivo no cache; o Formulário lê o texto digitado', async () => {
    const user = userEvent.setup();
    const { backend, queryClient } = open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    const textbox = await screen.findByRole(
      'textbox',
      { name: `Conteúdo de ${CREATE}` },
      { timeout: 10_000 },
    );
    const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
    if (!view) throw new Error('editor do CodeMirror não encontrado');
    for (const letter of '# comentário') {
      act(() => {
        view.dispatch({ changes: { from: view.state.doc.length, insert: letter } });
      });
    }
    const typed = `${CREATE_TEXT}# comentário`;
    expect(view.state.sliceDoc()).toBe(typed);
    const cached = (name: string) =>
      queryClient
        .getQueryCache()
        .getAll()
        .filter((query) => query.queryKey.includes(name));
    for (const name of ['form', 'restoreDefault']) {
      expect(cached(name).length, name).toBeLessThanOrEqual(1);
      expect(cached(name).some((query) => query.queryHash.includes('maxRotationSpeed'))).toBe(
        false,
      );
    }

    await toForm(user);
    expect(backend.callsOf('config_form').map((call) => call.args.text)).toEqual([typed]);
  });

  it('mostra rótulo do jar com a chave real, faixa, padrão e deduzido; axe nos dois modos', async () => {
    const user = userEvent.setup();
    const { backend } = open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` }, { timeout: 10_000 });
    expect(await axePage(document.body)).toHaveNoViolations();
    // No texto, o formulário não é montado (cada tecla mudaria a consulta).
    expect(backend.callsOf('config_form')).toHaveLength(0);

    const form = await toForm(user);
    expect(screen.getByRole('radio', { name: 'Formulário' }).getAttribute('aria-checked')).toBe(
      'true',
    );
    expect(within(form).getByText('Velocidade máxima de rotação')).toBeDefined();
    expect(within(form).getByText('kinetics.maxRotationSpeed')).toBeDefined();
    expect(within(form).getByText('Faixa: 64 a 1.024.')).toBeDefined();
    const defaults = [...form.querySelectorAll('.cfgform__def')].map((node) => node.textContent);
    expect(defaults[0]).toBe('padrão: 256 · do comentário do arquivo (Default:)');
    expect(defaults[1]).toContain('padrão: true');
    expect(defaults[1]).toContain('deduzido');
    expect(within(form).getByRole('switch', { name: 'kinetics.enabled' })).toBeDefined();
    expect(backend.callsOf('config_form')[0]?.args.text).toBe(CREATE_TEXT);
    expect(screen.queryByRole('button', { name: 'Buscar e substituir' })).toBeNull();
    // O aviso do NeoForge (chaves apagadas e valores corrigidos) continua no formulário.
    expect(
      screen.getByText(
        'Valores fora da faixa voltam ao padrão e chaves que o mod não conhece são apagadas quando o jogo abre.',
      ),
    ).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('CA-T12-02: mudar um valor muda uma linha e grava pelo Salvar de sempre', async () => {
    const user = userEvent.setup();
    const { backend, disk } = open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    const form = await toForm(user);
    const speed = within(form).getByRole('textbox', { name: 'Velocidade máxima de rotação' });
    await user.clear(speed);
    await user.type(speed, '512{Enter}');

    await screen.findByText('1 linha alterada, ainda não salva');
    expect(backend.callsOf('config_form_apply')[0]?.args).toEqual({
      path: CREATE,
      text: CREATE_TEXT,
      edits: [{ path: ['kinetics', 'maxRotationSpeed'], value: { type: 'integer', value: '512' } }],
    });
    // O formulário é refeito do texto novo.
    await waitFor(() => {
      expect(backend.callsOf('config_form').at(-1)?.args.text).toContain('maxRotationSpeed = 512');
    });

    await user.click(screen.getByRole('button', { name: 'Salvar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Salvar create-common.toml?' });
    await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));
    await screen.findByText('create-common.toml salvo.');
    expect(disk[CREATE]?.text).toBe(CREATE_TEXT.replace('= 256', '= 512'));

    // Liga/desliga aplica na hora.
    await user.click(within(form).getByRole('switch', { name: 'kinetics.enabled' }));
    await waitFor(() => {
      expect(backend.callsOf('config_form_apply').at(-1)?.args.edits).toEqual([
        { path: ['kinetics', 'enabled'], value: { type: 'bool', value: false } },
      ]);
    });
  });

  it('número fora da faixa ou que não é número fica no campo e não é aplicado', async () => {
    const user = userEvent.setup();
    const { backend } = open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    const form = await toForm(user);
    const speed = within(form).getByRole('textbox', { name: 'Velocidade máxima de rotação' });
    await user.clear(speed);
    await user.type(speed, '9000{Enter}');
    expect(
      await within(form).findByText(
        '9000 está fora da faixa. O jogo pode trocar por outro valor sem avisar.',
      ),
    ).toBeDefined();
    expect(speed.getAttribute('aria-invalid')).toBe('true');
    await user.clear(speed);
    await user.type(speed, '1.5{Enter}');
    expect(await within(form).findByText('Digite um número inteiro.')).toBeDefined();
    expect(backend.callsOf('config_form_apply')).toHaveLength(0);
    // O valor que não serve só existe no campo: conta como alteração não salva.
    expect(screen.getByText('Alterações não salvas neste arquivo')).toBeDefined();
  });

  describe('valor ainda sendo digitado no campo', () => {
    async function typing(value: string, options: Partial<Options> = {}) {
      const user = userEvent.setup();
      const opened = open(CREATE, {
        pack: { [CREATE]: entry(CREATE_TEXT), 'config/a.yml': entry('a: 1\n') },
        diff: false,
        ...options,
      });
      const form = await toForm(user);
      const speed = within(form).getByRole('textbox', { name: 'Velocidade máxima de rotação' });
      await user.clear(speed);
      await user.type(speed, value);
      return { ...opened, user, form, speed };
    }

    it('Ctrl+S sem sair do campo grava uma vez, com o valor novo, e o foco fica no campo', async () => {
      const { user, backend, speed } = await typing('512');
      expect(screen.getByText('Alterações não salvas neste arquivo')).toBeDefined();
      await user.keyboard('{Control>}ss{/Control}');
      await screen.findByText('create-common.toml salvo.');
      await screen.findByText('Sem alterações');
      expect(backend.callsOf('config_write').map((call) => call.args.text)).toEqual([
        CREATE_TEXT.replace('= 256', '= 512'),
      ]);
      expect(document.activeElement).toBe(speed);
      // Continuar digitando e salvar de novo parte do valor já salvo.
      await user.clear(speed);
      await user.type(speed, '640');
      await user.keyboard('{Control>}s{/Control}');
      await waitFor(() => {
        expect(backend.callsOf('config_write')).toHaveLength(2);
      });
      expect(backend.callsOf('config_write')[1]?.args.text).toBe(
        CREATE_TEXT.replace('= 256', '= 640'),
      );
    });

    it('com a confirmação ligada, Ctrl+S mostra as diferenças com o valor novo', async () => {
      const { user, backend } = await typing('512', { diff: true });
      await user.keyboard('{Control>}s{/Control}');
      const dialog = await screen.findByRole('dialog', { name: 'Salvar create-common.toml?' });
      expect(within(dialog).getByText(/maxRotationSpeed = 512/)).toBeDefined();
      await user.click(within(dialog).getByRole('button', { name: 'Salvar' }));
      await screen.findByText('create-common.toml salvo.');
      expect(backend.callsOf('config_write')).toHaveLength(1);
    });

    it('Ctrl+S com valor fora da faixa não grava nada e mostra o erro no campo', async () => {
      const { user, backend, form, speed } = await typing('9000');
      // Outra alteração já feita não é gravada sem a que está com erro.
      await user.click(within(form).getByRole('switch', { name: 'kinetics.enabled' }));
      await screen.findByText('1 linha alterada, ainda não salva');
      await user.keyboard('{Control>}s{/Control}');
      await within(form).findByText(/9000 está fora da faixa/);
      await waitFor(() => {
        expect(document.activeElement).toBe(speed);
      });
      expect(backend.callsOf('config_write')).toHaveLength(0);
      // A outra alteração continua no texto, à espera da correção.
      expect(backend.callsOf('config_form_apply')).toHaveLength(1);
      expect(screen.getByText('1 linha alterada, ainda não salva')).toBeDefined();
      expect(
        within(form).getByRole('switch', { name: 'kinetics.enabled' }).getAttribute('aria-checked'),
      ).toBe('false');
    });

    it('o botão Salvar vale para o valor que ainda está no campo', async () => {
      const { user, backend } = await typing('512');
      await user.click(screen.getByRole('button', { name: 'Salvar' }));
      await screen.findByText('create-common.toml salvo.');
      expect(backend.callsOf('config_write')).toHaveLength(1);
      expect(backend.callsOf('config_write')[0]?.args.text).toContain('= 512');
    });

    it('Desfazer as alterações limpa também o que está no campo', async () => {
      const { user, speed, form } = await typing('9000');
      await user.click(screen.getByRole('button', { name: 'Desfazer as alterações' }));
      const dialog = await screen.findByRole('alertdialog');
      await user.click(within(dialog).getByRole('button', { name: 'Desfazer as alterações' }));
      await screen.findByText('Sem alterações');
      expect(speed.isConnected).toBe(false);
      expect(
        within(form).getByRole('textbox', { name: 'Velocidade máxima de rotação' }),
      ).toHaveProperty('value', '256');
    });

    it('sair do arquivo pergunta, e Salvar e continuar leva o valor do campo', async () => {
      const { user, backend } = await typing('512');
      act(() => {
        // Sem o clique: o foco continua no campo, como no Alt+F4 ou num atalho.
        fireEvent.click(screen.getByRole('treeitem', { name: /a\.yml/ }));
      });
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: 'Salvar e continuar' }));
      await screen.findByRole('textbox', { name: 'Conteúdo de config/a.yml' });
      expect(backend.callsOf('config_write').map((call) => call.args.text)).toEqual([
        CREATE_TEXT.replace('= 256', '= 512'),
      ]);
    });

    it.each([
      { saida: 'abrir outro arquivo', salvar: 'Salvar e continuar' },
      { saida: 'fechar a janela', salvar: 'Salvar e fechar' },
    ])('$saida com valor recusado: diz o que corrigir e leva ao campo', async (exit) => {
      mockWindows('main');
      const { user, backend, form, speed } = await typing('9000');
      // O foco sai do campo antes do pedido de sair: não é devolver a quem abriu a pergunta.
      if (exit.salvar === 'Salvar e fechar') {
        await user.click(screen.getByRole('searchbox', { name: 'Buscar neste arquivo' }));
        await act(() => backend.emit('tauri://close-requested', null));
      } else {
        await user.click(screen.getByRole('treeitem', { name: /a\.yml/ }));
      }
      const ask = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(ask).getByRole('button', { name: exit.salvar }));

      await screen.findByText('Corrija o valor de “Velocidade máxima de rotação” antes de salvar.');
      await waitFor(() => {
        expect(document.activeElement).toBe(speed);
      });
      expect(ask.isConnected).toBe(false);
      expect(within(form).getByText(/9000 está fora da faixa/)).toBeDefined();
      expect(backend.callsOf('config_write')).toHaveLength(0);

      // Só vale para essa tentativa: desistir da próxima devolve o foco a quem abriu a pergunta.
      await user.clear(speed);
      await user.type(speed, '512');
      const other = screen.getByRole('treeitem', { name: /a\.yml/ });
      await user.click(other);
      const again = await screen.findByRole('alertdialog', { name: 'Sair sem salvar?' });
      await user.click(within(again).getByRole('button', { name: 'Continuar editando' }));
      await waitFor(() => {
        expect(document.activeElement).toBe(other);
      });
    });

    it('passar para o Texto leva o valor do campo; valor com erro segura no formulário', async () => {
      const { user, speed, form } = await typing('9000');
      await user.click(screen.getByRole('radio', { name: 'Texto' }));
      await within(form).findByText(/9000 está fora da faixa/);
      expect(screen.getByRole('radio', { name: 'Formulário' }).getAttribute('aria-checked')).toBe(
        'true',
      );
      await user.clear(speed);
      await user.type(speed, '512');
      await user.click(screen.getByRole('radio', { name: 'Texto' }));
      const textbox = await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
      expect(textbox.textContent).toContain('maxRotationSpeed = 512');
    });

    it('o que se digita enquanto a edição anterior volta do Rust não se perde', async () => {
      const { user, speed } = await typing('51');
      await user.type(speed, '2{Enter}0');
      await screen.findByText('1 linha alterada, ainda não salva');
      await waitFor(() => {
        expect(speed).toHaveProperty('value', '5120');
      });
    });
  });

  describe('controles que valem na hora', () => {
    /** Muda o controle e espera o formulário do texto novo chegar à tela. */
    const CASES = [
      {
        name: 'liga/desliga',
        before: 'enabled = true',
        after: 'enabled = false',
        change: async (form: HTMLElement) => {
          const control = within(form).getByRole('switch', { name: 'kinetics.enabled' });
          fireEvent.click(control);
          await waitFor(() => {
            expect(control.getAttribute('aria-checked')).toBe('false');
          });
        },
      },
      {
        name: 'opção',
        before: 'mode = fast',
        after: 'mode = fancy',
        change: async (form: HTMLElement) => {
          const control = within(form).getByRole('combobox', { name: 'kinetics.mode' });
          fireEvent.change(control, { target: { value: 'fancy' } });
          await waitFor(() => {
            expect(control).toHaveProperty('value', 'fancy');
          });
        },
      },
      {
        name: 'cor pelo seletor',
        before: 'tint = #ff0000',
        after: 'tint = #00ff00',
        change: async (form: HTMLElement) => {
          const row = form.querySelector<HTMLElement>('[data-key="kinetics.tint"]');
          const control = row?.querySelector<HTMLInputElement>('input[type="color"]');
          if (!row || !control) throw new Error('campo de cor não encontrado');
          fireEvent.change(control, { target: { value: '#00ff00' } });
          await waitFor(() => {
            expect(control.value).toBe('#00ff00');
          });
          // O campo de texto ao lado mostra a mesma cor.
          expect(within(row).getByRole('textbox')).toHaveProperty('value', '#00ff00');
        },
      },
    ] as const;

    it.each(CASES)('$name: Ctrl+S grava a mudança, sem voltar ao valor antigo', async (item) => {
      const user = userEvent.setup();
      const { backend } = open(CREATE, { pack: { [CREATE]: entry(LOOKS_TEXT) }, diff: false });
      const form = await toForm(user);
      await item.change(form);
      expect(screen.getByText('1 linha alterada, ainda não salva')).toBeDefined();
      await user.keyboard('{Control>}s{/Control}');
      await screen.findByText('Sem alterações');
      expect(backend.callsOf('config_write').map((call) => call.args.text)).toEqual([
        LOOKS_TEXT.replace(item.before, item.after),
      ]);
    });

    it('passar para o Texto mantém a mudança do liga/desliga', async () => {
      const user = userEvent.setup();
      open(CREATE, { pack: { [CREATE]: entry(LOOKS_TEXT) } });
      const form = await toForm(user);
      await CASES[0].change(form);
      await user.click(screen.getByRole('radio', { name: 'Texto' }));
      const textbox = await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
      expect(textbox.textContent).toContain('enabled = false');
    });
  });

  it('acrescentar um item à lista não tira o foco nem o que se digita no campo seguinte', async () => {
    const user = userEvent.setup();
    open(LISTS, { pack: { [LISTS]: entry(LISTS_TEXT) } });
    const form = await toForm(user);
    expect(within(form).getByText(/\(linha 7\)/)).toBeDefined();
    await user.type(within(form).getByRole('textbox', { name: 'nomes' }), '{Enter}c');
    const next = within(form).getByRole('textbox', { name: 'depois' });
    await user.tab();
    await user.keyboard('y');
    // O formulário do texto novo chegou, com as linhas de baixo deslocadas.
    await within(form).findByText(/\(linha 8\)/);
    expect(next.isConnected).toBe(true);
    expect(document.activeElement).toBe(next);
    expect(next).toHaveProperty('value', 'y');
  });

  describe('seletor de cor', () => {
    async function dragging(tint: string, colors: string[]) {
      const user = userEvent.setup();
      const text = LOOKS_TEXT.replace('#ff0000', tint);
      const { backend } = open(CREATE, { pack: { [CREATE]: entry(text) }, diff: false });
      const form = await toForm(user);
      const row = form.querySelector<HTMLElement>('[data-key="kinetics.tint"]');
      const picker = row?.querySelector<HTMLInputElement>('input[type="color"]');
      if (!row || !picker) throw new Error('campo de cor não encontrado');
      // Arrastar no seletor: um `input` por movimento.
      for (const color of colors) fireEvent.input(picker, { target: { value: color } });
      const applied = () =>
        backend.callsOf('config_form_apply').map((call) => (call.args.edits as FormEdit[])[0]);
      return { user, backend, text, picker, typed: within(row).getByRole('textbox'), applied };
    }

    const COLORS = Array.from({ length: 30 }, (_, step) => `#00${(170 + step).toString(16)}00`);

    it('arrastar mostra cada cor e aplica só a última, uma vez', async () => {
      const { picker, typed, applied } = await dragging('#FF0000', COLORS);
      expect(picker.value).toBe('#00c700');
      // Maiúsculas como o arquivo escreve.
      expect(typed).toHaveProperty('value', '#00C700');
      expect(applied()).toHaveLength(0);
      // Fechar o seletor: o `change` nativo, e depois o foco sai do campo.
      fireEvent(picker, new Event('change', { bubbles: true }));
      fireEvent.blur(picker);
      await screen.findByText('1 linha alterada, ainda não salva');
      expect(applied()).toEqual([
        { path: ['kinetics', 'tint'], value: { type: 'string', value: '#00C700' } },
      ]);
    });

    it('sem o change, sair do campo aplica a cor', async () => {
      const { picker, applied } = await dragging('#ff0000', COLORS);
      fireEvent.blur(picker);
      await screen.findByText('1 linha alterada, ainda não salva');
      expect(applied().map((edit) => edit?.value.value)).toEqual(['#00c700']);
    });

    it('Ctrl+S com o seletor aberto grava a cor que está nele', async () => {
      const { user, backend, text } = await dragging('#ff0000', COLORS);
      await user.keyboard('{Control>}s{/Control}');
      await screen.findByText('create-common.toml salvo.');
      expect(backend.callsOf('config_write').map((call) => call.args.text)).toEqual([
        text.replace('#ff0000', '#00c700'),
      ]);
    });

    it('uma cor pela metade no texto ao lado não vai para o seletor', async () => {
      const { user, picker, typed } = await dragging('#ff0000', []);
      await user.clear(typed);
      await user.type(typed, '#00ff');
      expect(picker.value).toBe('#ff0000');
      await user.type(typed, '00');
      expect(picker.value).toBe('#00ff00');
    });
  });

  it('edição não confirmada cai para o texto com o motivo, sem mudar nada', async () => {
    const user = userEvent.setup();
    open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) }, applyFails: true });
    const form = await toForm(user);
    await user.click(within(form).getByRole('switch', { name: 'kinetics.enabled' }));
    await screen.findByText(/Esta mudança não pôde ser feita pelo formulário/);
    expect(screen.getByText(/O Warden não conseguiu confirmar/)).toBeDefined();
    const textbox = await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
    expect(textbox.textContent).toContain('enabled = true');
    expect(screen.getByText('Sem alterações')).toBeDefined();
    // Escolher Formulário de novo tenta outra vez.
    await user.click(screen.getByRole('radio', { name: 'Formulário' }));
    await screen.findByRole('group', { name: /^Campos de / });
  });

  it('arquivo só texto mostra o motivo; o modo escolhido vale para o próximo arquivo', async () => {
    const user = userEvent.setup();
    open(CREATE, {
      pack: { [CREATE]: entry(CREATE_TEXT), 'config/a.yml': entry('a: 1\n') },
    });
    await toForm(user);
    await user.click(await screen.findByRole('treeitem', { name: /a\.yml/ }));
    await screen.findByText('Este arquivo só pode ser editado como texto.');
    expect(
      screen.getByText(
        'O formulário funciona com TOML, JSON, JSON5, .properties, .cfg do Forge e options.txt.',
      ),
    ).toBeDefined();
    expect(screen.getByRole('radio', { name: 'Formulário' }).getAttribute('aria-disabled')).toBe(
      'true',
    );
    await screen.findByRole('textbox', { name: 'Conteúdo de config/a.yml' });

    // Voltando ao TOML, ele abre no formulário (o último modo escolhido).
    await user.click(screen.getByRole('treeitem', { name: /create-common\.toml/ }));
    await screen.findByRole('group', { name: `Campos de ${CREATE}` });
  });

  it('"Editar este trecho como texto" abre o texto', async () => {
    const user = userEvent.setup();
    open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    const form = await toForm(user);
    expect(within(form).getByText('Lista de objetos: edite no texto. (linha 3)')).toBeDefined();
    await user.click(
      within(form).getByRole('button', { name: 'Editar este trecho como texto (kinetics.lista)' }),
    );
    await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
    expect(screen.getByRole('radio', { name: 'Texto' }).getAttribute('aria-checked')).toBe('true');
    await waitFor(() => {
      expect(screen.getByText(/linha 3, coluna 1/)).toBeDefined();
    });
    // O pedido vale uma vez: voltar ao formulário e ao texto não puxa de novo o foco para a linha.
    await user.click(screen.getByRole('radio', { name: 'Formulário' }));
    await screen.findByRole('group', { name: `Campos de ${CREATE}` });
    const text = screen.getByRole('radio', { name: 'Texto' });
    await user.click(text);
    await screen.findByRole('textbox', { name: `Conteúdo de ${CREATE}` });
    expect(document.activeElement).toBe(text);
  });

  it('valor em várias linhas, chave sem "=" e lista sem leitura item por item ficam no texto', async () => {
    const user = userEvent.setup();
    const { backend } = open(SNIPPETS, {
      pack: { [SNIPPETS]: entry('a=1\nlonga=um \\\n  dois\n\nsozinha\nlista=x\n') },
    });
    const form = await toForm(user);
    expect(
      within(form).getByText(
        'Valor escrito em várias linhas: edite no texto para manter o jeito do arquivo. (linha 2)',
      ),
    ).toBeDefined();
    expect(
      within(form).getByText('Chave sem valor e sem "=": edite no texto. (linha 4)'),
    ).toBeDefined();
    expect(
      within(form).getByText(
        'Lista escrita de um jeito que o formulário não edita item por item: edite no texto. (linha 5)',
      ),
    ).toBeDefined();
    // Entrar e sair da lista sem mudar nada não regrava (o item `""` ficaria de fora).
    await user.click(within(form).getByRole('textbox', { name: 'vazios' }));
    await user.tab();
    expect(backend.callsOf('config_form_apply')).toEqual([]);
    await user.click(
      within(form).getByRole('button', { name: 'Editar este trecho como texto (longa)' }),
    );
    await screen.findByRole('textbox', { name: `Conteúdo de ${SNIPPETS}` });
    await waitFor(() => {
      expect(screen.getByText(/linha 2, coluna 1/)).toBeDefined();
    });
  });

  it('Desfazer as alterações no formulário volta ao texto salvo', async () => {
    const user = userEvent.setup();
    open(CREATE, { pack: { [CREATE]: entry(CREATE_TEXT) } });
    const form = await toForm(user);
    await user.click(within(form).getByRole('switch', { name: 'kinetics.enabled' }));
    await screen.findByText('1 linha alterada, ainda não salva');
    await user.click(screen.getByRole('button', { name: 'Desfazer as alterações' }));
    const dialog = await screen.findByRole('alertdialog');
    await user.click(within(dialog).getByRole('button', { name: 'Desfazer as alterações' }));
    await screen.findByText('Sem alterações');
    await waitFor(() => {
      expect(
        within(form).getByRole('switch', { name: 'kinetics.enabled' }).getAttribute('aria-checked'),
      ).toBe('true');
    });
  });

  it('"Não substituir se o jogador já tiver" grava e atualiza todas as telas do pack', async () => {
    const user = userEvent.setup();
    const { backend } = open('options.txt', { pack: { 'options.txt': entry('fov:0.5\n') } });
    const option = await screen.findByRole('checkbox', {
      name: /Não substituir se o jogador já tiver/,
    });
    expect(option).toHaveProperty('checked', false);
    const before = {
      tree: backend.callsOf('config_overview').length,
      row: backend.callsOf('pack_get').length,
      preserve: backend.callsOf('config_preserve').length,
      read: backend.callsOf('config_read').length,
    };
    await user.click(option);
    await screen.findByText('options.txt não substitui mais o do jogador.');

    expect(backend.callsOf('config_set_preserve')[0]?.args).toMatchObject({
      path: 'options.txt',
      preserve: true,
    });
    await waitFor(() => {
      expect(backend.callsOf('config_overview').length).toBeGreaterThan(before.tree);
      expect(backend.callsOf('pack_get').length).toBeGreaterThan(before.row);
      expect(backend.callsOf('config_preserve').length).toBeGreaterThan(before.preserve);
      expect(backend.callsOf('config_read').length).toBeGreaterThan(before.read);
    });
    await waitFor(() => {
      expect(
        screen.getByRole('checkbox', { name: /Não substituir se o jogador já tiver/ }),
      ).toHaveProperty('checked', true);
    });
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('arquivo fora do índice: a opção fica desligada com a explicação', async () => {
    open('options.txt', {
      pack: { 'options.txt': entry('fov:0.5\n') },
      preserve: { inIndex: false, preserve: false },
    });
    const option = await screen.findByRole('checkbox', {
      name: /Não substituir se o jogador já tiver/,
    });
    expect(option).toHaveProperty('disabled', true);
    expect(screen.getByText('Salve o arquivo uma vez para poder usar esta opção.')).toBeDefined();
  });

  it('"Copiar para defaultconfigs/" pede confirmação para substituir e devolve o foco', async () => {
    const user = userEvent.setup();
    const SERVER = 'config/create-server.toml';
    const { backend } = open(SERVER, {
      pack: { [SERVER]: entry('speed = 2\n') },
      copy: [
        { kind: 'needsOverwrite', target: 'defaultconfigs/create-server.toml' },
        { kind: 'copied', target: 'defaultconfigs/create-server.toml' },
      ],
    });
    const button = await screen.findByRole('button', { name: 'Copiar para defaultconfigs/' });
    const treeCalls = backend.callsOf('config_overview').length;
    await user.click(button);
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Substituir defaultconfigs/create-server.toml?',
    });
    await user.click(within(dialog).getByRole('button', { name: 'Substituir' }));
    await screen.findByText('Copiado para defaultconfigs/create-server.toml.');
    expect(
      backend.callsOf('config_copy_to_defaultconfigs').map((call) => call.args.overwrite),
    ).toEqual([false, true]);
    await waitFor(() => {
      expect(backend.callsOf('config_overview').length).toBeGreaterThan(treeCalls);
    });
    await waitFor(() => {
      expect(document.activeElement).toBe(
        screen.getByRole('button', { name: 'Copiar para defaultconfigs/' }),
      );
    });
    await screen.findByRole('treeitem', { name: /create-server\.toml/ });
  });

  it('com alterações não salvas, a cópia pede para salvar antes', async () => {
    const user = userEvent.setup();
    const SERVER = 'config/create-server.toml';
    const { backend } = open(SERVER, { pack: { [SERVER]: entry('enabled = true\n') } });
    const form = await toForm(user);
    await user.click(within(form).getByRole('switch', { name: 'kinetics.enabled' }));
    await screen.findByText('1 linha alterada, ainda não salva');
    const button = screen.getByRole('button', { name: 'Copiar para defaultconfigs/' });
    expect(button.getAttribute('aria-disabled')).toBe('true');
    await user.hover(button);
    expect(
      await screen.findByRole('tooltip', { name: 'Salve as alterações antes de copiar.' }),
    ).toBeDefined();
    await user.click(button);
    expect(backend.callsOf('config_copy_to_defaultconfigs')).toHaveLength(0);
  });
});
