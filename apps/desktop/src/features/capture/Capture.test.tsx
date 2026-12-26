/**
 * "O que mudou durante o teste" (SPEC T15; C-03) no app inteiro com o backend simulado: o bloco
 * no resultado do teste, a pré-seleção, trazer para o pack (só o escolhido, com os dados da tela
 * relidos), descartar, o conflito de três vias, os mods colocados à mão, o aviso do cabeçalho e a
 * pergunta antes de testar de novo.
 */
import { EditorView } from '@codemirror/view';
import { QueryClient } from '@tanstack/react-query';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent, { type UserEvent } from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type {
  CaptureApplyRequest,
  CaptureView,
  PackRow,
  TestRequest,
} from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { ipcError, type Handler } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { renderApp } from '../../test/render';
import { editorBackend } from '../pack-editor/testing';
import { makeSession, makeSessionView } from '../test/test.fixtures';
import { makeSavePreview } from '../versioning/versioning.fixtures';
import { useTestStore } from '../test/store';
import { JEI_MATCH, OPTIONS, SESSION, fileView, makeCapture } from './capture.fixtures';

afterEach(() => {
  useTestStore.setState({ game: null, runs: {}, packChanged: {} });
  vi.restoreAllMocks();
});

const session = makeSession({ id: SESSION });

/** O pack com a sessão gravada e a captura dada (que pode mudar durante o teste). */
function setup(capture: () => CaptureView | null, handlers: Record<string, Handler> = {}) {
  return editorBackend({
    handlers: {
      test_sessions_list: () => [session],
      test_session_get: () => makeSessionView(session, []),
      capture_get: () => capture(),
      capture_identify: () => ({
        items: [
          { path: 'mods/jei-1.20.1-forge-15.20.0.112.jar', found: JEI_MATCH },
          { path: 'mods/desconhecido.jar', found: null },
        ],
        failed: [],
      }),
      ...handlers,
    },
  });
}

async function openResult(url: string) {
  renderApp(`${url}/teste`);
  return screen.findByRole('region', { name: 'O que mudou durante o teste' }, { timeout: 10_000 });
}

function header() {
  return screen.getByRole('banner', { name: 'Pack aberto' });
}

describe('O que mudou durante o teste no resultado (T15)', () => {
  it('mostra os grupos com a pré-seleção da SPEC e o resumo em linguagem simples', async () => {
    const { url } = setup(() => makeCapture());
    const block = await openResult(url);
    expect(within(block).getByText(/^Durante o teste, 6 arquivos mudaram/)).toBeDefined();
    // Config do pack: marcada, com a diferença por valor.
    expect(
      within(block).getByRole('checkbox', {
        name: 'Trazer config/sodium-options.json para o pack',
      }),
    ).toHaveProperty('checked', true);
    expect(within(block).getByText('quality.weather_quality')).toBeDefined();
    // options.txt por chave: a que já existia marcada, a nova desmarcada; as voláteis escondidas.
    expect(
      within(block).getByRole('checkbox', { name: 'Trazer renderDistance para o pack' }),
    ).toHaveProperty('checked', true);
    expect(
      within(block).getByRole('checkbox', { name: 'Trazer key_key.zoom para o pack' }),
    ).toHaveProperty('checked', false);
    expect(
      within(block).getByText(
        'As 3 mudanças automáticas do jogo (versão, janela, último servidor) ficam escondidas.',
      ),
    ).toBeDefined();
    // Config de mundo: desmarcada, com o destino.
    expect(
      within(block).getByRole('checkbox', {
        name: 'Trazer saves/Mundo de teste/serverconfig/create-server.toml para o pack',
      }),
    ).toHaveProperty('checked', false);
    expect(
      within(block).getByText(
        'Se trouxer, vai para defaultconfigs/create-server.toml e vale para todo mundo novo dos jogadores.',
      ),
    ).toBeDefined();
    // Arquivos criados pelos mods: recolhidos e desmarcados.
    const generated = within(block).getByText(/^Arquivo criado pelos mods \(1\)/);
    expect(generated.closest('details')?.open).toBe(false);
    expect(
      within(block).getByText(
        '2 arquivos só foram reformatados pelo jogo (mesmos valores) e não aparecem.',
      ),
    ).toBeDefined();
    expect(
      within(block).getByRole('button', { name: 'Trazer 2 selecionados para o pack' }),
    ).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('opção apagada no pack durante o teste começa desmarcada e a tela diz que foi apagada', async () => {
    const { url } = setup(() =>
      makeCapture({
        files: [
          {
            ...OPTIONS,
            conflict: {
              packValues: [{ key: 'renderDistance', before: '12', after: null }],
              mergeable: true,
            },
          },
        ],
      }),
    );
    const block = await openResult(url);
    expect(
      within(block).getByRole('checkbox', { name: 'Trazer renderDistance para o pack' }),
    ).toHaveProperty('checked', false);
    expect(
      within(block).getByText('No pack, esta opção foi apagada durante o teste.'),
    ).toBeDefined();
    expect(within(block).queryByText(/^No pack, o valor desta opção é/)).toBeNull();
  });

  it('opção com outro valor no pack começa desmarcada e a tela mostra o valor do pack', async () => {
    const { url } = setup(() =>
      makeCapture({
        files: [
          {
            ...OPTIONS,
            conflict: {
              packValues: [{ key: 'renderDistance', before: '12', after: '10' }],
              mergeable: true,
            },
          },
        ],
      }),
    );
    const block = await openResult(url);
    expect(
      within(block).getByRole('checkbox', { name: 'Trazer renderDistance para o pack' }),
    ).toHaveProperty('checked', false);
    expect(within(block).getByText('No pack, o valor desta opção é 10.')).toBeDefined();
  });

  it('CA-T15-01: trazer manda só as escolhas e relê tudo o que mostra o pack', async () => {
    let capture: CaptureView | null = makeCapture();
    let unsaved = 0;
    let row: PackRow | null = null;
    const result = setup(() => capture, {
      // A linha do pack (alterações não salvas do cabeçalho) vem do disco a cada leitura.
      pack_get: () => ({ ...row, unsavedFiles: unsaved }),
      packs_list: () => [{ ...row, unsavedFiles: unsaved }],
      capture_apply: ({ request }) => {
        capture = { ...makeCapture(), status: { kind: 'applied', count: 1 }, needsReview: false };
        unsaved = 1;
        return {
          count: (request as CaptureApplyRequest).optionKeys.length,
          files: ['options.txt'],
        };
      },
    });
    row = result.row;
    const { backend, url } = result;
    const spy = vi.spyOn(QueryClient.prototype, 'invalidateQueries');
    const keysOf = () => spy.mock.calls.map(([filters]) => filters?.queryKey);
    const user = userEvent.setup();
    const block = await openResult(url);
    expect(within(header()).getByRole('button', { name: 'Salvar versão' })).toBeDefined();
    // Só a distância de renderização.
    await user.click(
      within(block).getByRole('checkbox', {
        name: 'Trazer config/sodium-options.json para o pack',
      }),
    );
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    );

    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(backend.callsOf('capture_apply')[0]?.args.request).toEqual({
      sessionId: SESSION,
      files: [],
      optionKeys: ['renderDistance'],
      expectedOptionsSha256: 'pack-options.txt',
    });
    const dialog = await screen.findByRole('dialog', { name: '1 mudança trazida para o pack' });
    expect(within(dialog).getByText(/aparecem em Alterações não salvas/)).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Continuar editando' }));
    // Dados atuais: o cabeçalho (linha do pack), a lista de Meus packs e a captura relidos.
    expect(
      await within(header()).findByRole('button', {
        name: 'Salvar versão, 1 alteração não salva',
      }),
    ).toBeDefined();
    // A lista de Meus packs (fora da tela agora) fica marcada para reler.
    expect(keysOf()).toContainEqual(['packs', 'list']);
    expect(
      await screen.findByText('Mudanças deste teste revisadas: 1 mudança foi trazida para o pack.'),
    ).toBeDefined();
    expect(
      within(header()).queryByRole('button', { name: 'Mudanças do teste para revisar' }),
    ).toBeNull();
  });

  it('marcar a mesma config em outro mundo desmarca a primeira: as duas têm um destino só', async () => {
    const world = (name: string) =>
      fileView({
        path: `saves/${name}/serverconfig/x.toml`,
        group: 'worldConfig',
        selected: false,
        packPath: 'defaultconfigs/x.toml',
        managed: false,
      });
    const { url } = setup(() => makeCapture({ files: [world('A'), world('B')] }));
    const user = userEvent.setup();
    const block = await openResult(url);
    const box = (name: string) =>
      within(block).getByRole('checkbox', {
        name: `Trazer saves/${name}/serverconfig/x.toml para o pack`,
      });
    await user.click(box('A'));
    await user.click(box('B'));
    expect(box('A')).toHaveProperty('checked', false);
    expect(box('B')).toHaveProperty('checked', true);
    expect(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    ).toBeDefined();
  });

  it('"Salvar versão" depois de trazer abre o diálogo Salvar versão', async () => {
    let capture: CaptureView | null = makeCapture({ files: [fileView()] });
    const { url } = setup(() => capture, {
      capture_apply: () => {
        capture = {
          ...makeCapture({ files: [fileView()] }),
          status: { kind: 'applied', count: 1 },
        };
        return { count: 1, files: ['config/sodium-options.json'] };
      },
      version_save_preview: () => makeSavePreview(),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    );
    const dialog = await screen.findByRole('dialog', { name: '1 mudança trazida para o pack' });
    await user.click(within(dialog).getByRole('button', { name: 'Salvar versão' }));
    expect(await screen.findByRole('dialog', { name: 'Salvar versão' })).toBeDefined();
  });

  it('erro ao trazer (o pack mudou depois da lista) aparece e nada some da tela', async () => {
    const { url } = setup(() => makeCapture(), {
      capture_apply: () =>
        ipcError(
          makeAppError(
            { domain: 'app', code: 'CAPTURE_STALE' },
            { params: { path: 'config/sodium-options.json' } },
          ),
        ),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 2 selecionados para o pack' }),
    );
    expect(
      await screen.findByText(
        'O arquivo config/sodium-options.json mudou depois que a lista apareceu. Nada foi gravado: confira a lista atualizada e tente de novo.',
      ),
    ).toBeDefined();
    expect(screen.getByRole('region', { name: 'O que mudou durante o teste' })).toBeDefined();
  });

  it('Descartar tudo pede confirmação, descarta e mostra o resumo', async () => {
    let capture: CaptureView | null = makeCapture();
    const { backend, url, row } = setup(() => capture, {
      capture_discard: () => {
        capture = { ...makeCapture(), status: { kind: 'discarded' }, needsReview: false };
        return 1;
      },
    });
    const spy = vi.spyOn(QueryClient.prototype, 'invalidateQueries');
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(within(block).getByRole('button', { name: 'Descartar tudo' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Descartar as mudanças deste teste?',
    });
    await user.click(within(dialog).getByRole('button', { name: 'Descartar mudanças' }));
    expect(
      await screen.findByText(
        'Mudanças deste teste descartadas: no próximo teste, a instância de teste volta a ter as configs do pack.',
      ),
    ).toBeDefined();
    expect(backend.callsOf('capture_discard')[0]?.args).toMatchObject({ sessionId: SESSION });
    // As configs do pack voltam na instância de teste: a origem "Instância de teste" de Configs
    // é relida.
    expect(spy.mock.calls.map(([filters]) => filters?.queryKey)).toContainEqual([
      'pack',
      row.id,
      'configs',
    ]);
  });

  it('nada mudou: só uma linha; sessão de outro teste: nada', async () => {
    const empty = setup(() => makeCapture({ files: [], needsReview: false, reformatted: 1 }));
    renderApp(`${empty.url}/teste`);
    expect(
      await screen.findByText(
        /^Durante o teste, nada mudou nas configs nem nas opções do jogo\. 1 arquivo só foi reformatado/,
      ),
    ).toBeDefined();
  });

  it('a captura de outro teste não aparece no resultado desta sessão', async () => {
    const { backend, url } = setup(() => makeCapture({ sessionId: 'outro' }));
    renderApp(`${url}/teste`);
    await screen.findByRole('heading', { level: 1, name: 'O jogo fechou normalmente' });
    await waitFor(() => {
      expect(backend.callsOf('capture_get').length).toBeGreaterThanOrEqual(1);
    });
    expect(screen.queryByRole('region', { name: 'O que mudou durante o teste' })).toBeNull();
  });

  it('Ver diferença mostra o texto antes e depois', async () => {
    const { url } = setup(() => makeCapture(), {
      capture_texts: () => ({
        base: 'a = 1\n',
        instance: 'a = 2\n',
        pack: 'a = 1\n',
        packSha256: 'x',
        lineEnding: '\n',
      }),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(
      within(block).getByRole('button', { name: 'Ver diferença de config/sodium-options.json' }),
    );
    const dialog = await screen.findByRole('dialog', {
      name: 'Diferença de texto: config/sodium-options.json',
    });
    expect(await within(dialog).findByText('a = 2')).toBeDefined();
    const close = within(dialog)
      .getAllByRole('button', { name: 'Fechar' })
      .find((button) => button.textContent === 'Fechar');
    if (!close) throw new Error('botão Fechar do rodapé ausente');
    await user.click(close);
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    // O foco volta para quem abriu.
    expect(document.activeElement?.textContent).toBe('Ver diferença');
  });
});

/** O CodeMirror do diálogo "Editar e combinar". */
async function mergeView(dialog: HTMLElement): Promise<EditorView> {
  const textbox = await within(dialog).findByRole('textbox', { name: /^Texto combinado de/ });
  const view = EditorView.findFromDOM(textbox.closest<HTMLElement>('.cm-editor') ?? textbox);
  if (!view) throw new Error('O editor não abriu.');
  return view;
}

describe('conflito de três vias (CA-T15-05)', () => {
  const conflict = () =>
    makeCapture({
      files: [
        fileView(
          { path: 'config/create-common.toml' },
          {
            packSha256: 'pack-agora',
            conflict: {
              packValues: [{ key: 'maxRotationSpeed', before: '128', after: '256' }],
              mergeable: true,
            },
          },
        ),
      ],
    });
  const texts = () => ({
    base: 'maxRotationSpeed = 128\nstressMultiplier = 1.0\n',
    pack: 'maxRotationSpeed = 256\nstressMultiplier = 1.0\n',
    instance: 'maxRotationSpeed = 128\nstressMultiplier = 2.0\n',
    packSha256: 'pack-agora',
    lineEnding: '\n',
  });

  it('mostra as duas mudanças e as escolhas; "Juntar as duas" vem marcada e vai no pedido', async () => {
    const { backend, url } = setup(conflict, {
      capture_texts: texts,
      capture_apply: () => ({ count: 1, files: ['config/create-common.toml'] }),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    expect(within(block).getByText('O mesmo arquivo mudou no pack e no jogo')).toBeDefined();
    expect(await within(block).findByText('No pack (diferente do início do teste)')).toBeDefined();
    expect(within(block).getByText('No jogo (mudou durante o teste)')).toBeDefined();
    const choices = within(block).getByRole('group', {
      name: 'O que fazer com config/create-common.toml',
    });
    expect(within(choices).getByRole('radio', { name: /Juntar as duas/ })).toHaveProperty(
      'checked',
      true,
    );
    await user.click(within(choices).getByRole('radio', { name: /Usar a do jogo/ }));
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(
      (backend.callsOf('capture_apply')[0]?.args.request as CaptureApplyRequest).files,
    ).toEqual([
      {
        path: 'config/create-common.toml',
        resolution: { kind: 'take' },
        expectedPackSha256: 'pack-agora',
      },
    ]);
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('"Manter a do pack" não manda nada; "Editar e combinar" manda o texto do editor', async () => {
    const { backend, url } = setup(conflict, {
      capture_texts: texts,
      capture_apply: () => ({ count: 1, files: ['config/create-common.toml'] }),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    const choices = await within(block).findByRole('group', {
      name: 'O que fazer com config/create-common.toml',
    });
    await user.click(within(choices).getByRole('radio', { name: /Manter a do pack/ }));
    expect(
      within(block).getByRole('button', { name: 'Trazer selecionados para o pack' }),
    ).toHaveProperty('disabled', true);

    await waitFor(() => {
      expect(within(choices).getByRole('radio', { name: /Editar e combinar/ })).toHaveProperty(
        'disabled',
        false,
      );
    });
    await user.click(within(choices).getByRole('radio', { name: /Editar e combinar/ }));
    const editor = await screen.findByRole('dialog', {
      name: 'Editar e combinar: config/create-common.toml',
    });
    await user.click(within(editor).getByRole('button', { name: 'Usar este texto' }));
    expect(
      await within(block).findByText('Combinado à mão: o texto do editor vai para o pack.'),
    ).toBeDefined();
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(
      (backend.callsOf('capture_apply')[0]?.args.request as CaptureApplyRequest).files[0]
        ?.resolution,
    ).toEqual({ kind: 'edited', text: texts().pack });
  });

  /** Abre "Editar e combinar" num pack com os textos dados. */
  async function openMerge(captureTexts: Handler = texts) {
    const { backend, url } = setup(conflict, {
      capture_texts: captureTexts,
      capture_apply: () => ({ count: 1, files: ['config/create-common.toml'] }),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    await waitFor(() => {
      expect(edit).toHaveProperty('disabled', false);
    });
    await user.click(edit);
    const dialog = await screen.findByRole('dialog', {
      name: 'Editar e combinar: config/create-common.toml',
    });
    return { backend, user, block, dialog, view: await mergeView(dialog) };
  }

  it.each([
    { name: 'LF', pack: '\n', game: '\r\n' },
    { name: 'CRLF', pack: '\r\n', game: '\n' },
  ])('o editor segue o fim de linha do pack ($name), não o do jogo', async ({ pack, game }) => {
    const { backend, user, block, dialog, view } = await openMerge(() => ({
      ...texts(),
      pack: `a = 1${pack}b = 2${pack}`,
      instance: `a = 1${game}b = 3${game}`,
      lineEnding: '\r\n',
    }));
    // Uma linha na tela por linha do arquivo, mais a vazia do fim.
    expect(dialog.querySelectorAll('.cm-line')).toHaveLength(3);
    act(() => {
      view.focus();
    });
    await user.keyboard('{Enter}');
    await user.click(within(dialog).getByRole('button', { name: 'Usar este texto' }));
    await user.click(
      await within(block).findByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(
      (backend.callsOf('capture_apply')[0]?.args.request as CaptureApplyRequest).files[0]
        ?.resolution,
    ).toEqual({ kind: 'edited', text: `${pack}a = 1${pack}b = 2${pack}` });
  });

  const DISCARD = 'Descartar o que você mudou no texto?';
  const type = (view: EditorView) => {
    act(() => {
      view.dispatch({ changes: { from: 0, insert: 'meu = 1\n' } });
      view.focus();
    });
  };

  it.each([
    { how: 'Esc', leave: (user: UserEvent) => user.keyboard('{Escape}') },
    {
      how: 'clique fora',
      leave: (user: UserEvent, dialog: HTMLElement) =>
        user.click(dialog.closest('.scrim') ?? document.body),
    },
    {
      how: 'botão Fechar',
      leave: (user: UserEvent, dialog: HTMLElement) =>
        user.click(within(dialog).getByRole('button', { name: 'Fechar' })),
    },
    {
      how: 'Cancelar',
      leave: (user: UserEvent, dialog: HTMLElement) =>
        user.click(within(dialog).getByRole('button', { name: 'Cancelar' })),
    },
  ])('com o texto alterado, $how pergunta antes de descartar', async ({ leave }) => {
    const { user, block, dialog, view } = await openMerge();
    type(view);
    await leave(user, dialog);
    const ask = await screen.findByRole('alertdialog', { name: DISCARD });
    expect(await axePage(document.body)).toHaveNoViolations();
    await user.click(within(ask).getByRole('button', { name: 'Continuar editando' }));
    await waitFor(() => {
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
    expect(dialog.isConnected).toBe(true);
    expect(view.state.sliceDoc()).toBe(`meu = 1\n${texts().pack}`);

    await leave(user, dialog);
    await user.click(await screen.findByRole('button', { name: 'Descartar o texto' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(screen.queryByRole('alertdialog')).toBeNull();
    // A escolha de antes continua valendo, e o foco volta para quem abriu.
    expect(within(block).getByRole('radio', { name: /Juntar as duas/ })).toHaveProperty(
      'checked',
      true,
    );
    expect(document.activeElement).toBe(
      within(block).getByRole('radio', { name: /Editar e combinar/ }),
    );
  });

  it('sem alteração, Esc fecha "Editar e combinar" direto', async () => {
    const { user, dialog } = await openMerge();
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(dialog.isConnected).toBe(false);
    });
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it.each(['campo da busca', 'texto'])(
    'com a busca do editor aberta e o foco no %s, Esc fecha só a busca',
    async (focus) => {
      const { user, dialog, view } = await openMerge();
      type(view);
      await user.keyboard('{Control>}f{/Control}');
      expect(dialog.querySelector('.cm-search')).not.toBeNull();
      if (focus === 'texto') {
        act(() => {
          view.focus();
        });
      }
      await user.keyboard('{Escape}');
      expect(dialog.querySelector('.cm-search')).toBeNull();
      expect(dialog.isConnected).toBe(true);
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect(view.hasFocus).toBe(true);
      // Sem a busca, o Esc seguinte é o do diálogo.
      await user.keyboard('{Escape}');
      expect(await screen.findByRole('alertdialog', { name: DISCARD })).toBeDefined();
    },
  );

  const NOT_TEXT = 'Este arquivo não é texto: a diferença não pode ser mostrada.';
  const NO_BASE =
    'O Warden não guardou o texto deste arquivo no início do teste: a diferença não pode ser mostrada.';

  it.each([
    ['pack', { pack: null }],
    ['jogo', { instance: null }],
  ])('sem texto no lado do %s, "Editar e combinar" fica desligado', async (_side, missing) => {
    const { url } = setup(conflict, { capture_texts: () => ({ ...texts(), ...missing }) });
    const block = await openResult(url);
    expect(await within(block).findAllByText(NOT_TEXT)).toHaveLength(1);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    expect(edit).toHaveProperty('disabled', true);
    expect(
      within(block).getByText('Este arquivo não é texto: não dá para combinar no editor.'),
    ).toBeDefined();
    // As outras escolhas continuam valendo.
    expect(within(block).getByRole('radio', { name: /Usar a do jogo/ })).toHaveProperty(
      'disabled',
      false,
    );
  });

  it('arquivo apagado no pack não é "sem texto": dá para editar e a diferença aparece', async () => {
    const { url } = setup(conflict, {
      capture_texts: () => ({ ...texts(), pack: null, packSha256: null }),
    });
    const block = await openResult(url);
    await waitFor(() => {
      expect(within(block).getByRole('radio', { name: /Editar e combinar/ })).toHaveProperty(
        'disabled',
        false,
      );
    });
    expect(within(block).queryByText(NOT_TEXT)).toBeNull();
  });

  it('sem a versão do início do teste, a tela e o editor dizem isso em vez de "tudo acrescentado"', async () => {
    const { url } = setup(conflict, { capture_texts: () => ({ ...texts(), base: null }) });
    const block = await openResult(url);
    expect(await within(block).findAllByText(NO_BASE)).toHaveLength(2);
    expect(within(block).queryByText('Adicionada:')).toBeNull();
    await userEvent.setup().click(within(block).getByRole('radio', { name: /Editar e combinar/ }));
    const editor = await screen.findByRole('dialog', {
      name: 'Editar e combinar: config/create-common.toml',
    });
    expect(within(editor).getByText(NO_BASE)).toBeDefined();
  });
});

describe('o pack muda com a revisão aberta: a tela, o contador e o pedido são os mesmos', () => {
  const PATH = 'config/create-common.toml';
  const OTHER = 'config/outra.toml';
  const applied = () => ({ count: 1, files: [OTHER] });
  const requestOf = (args: Record<string, unknown> | undefined) =>
    args?.request as CaptureApplyRequest;
  const plain = () => makeCapture({ files: [fileView({ path: PATH }), fileView({ path: OTHER })] });
  const conflicted = (packSha256: string, mergeable = false) =>
    makeCapture({
      files: [
        fileView({ path: PATH }, { packSha256, conflict: { packValues: [], mergeable } }),
        fileView({ path: OTHER }),
      ],
    });
  const textsOf = (pack: string, packSha256: string) => ({
    base: 'a = 1\n',
    pack,
    instance: 'a = 3\n',
    packSha256,
    lineEnding: '\n',
  });

  /** Outro programa mudou o pack (repete até o ouvinte do evento estar ligado). */
  async function externalChange(
    backend: ReturnType<typeof setup>['backend'],
    done: () => void | Promise<void>,
  ) {
    await waitFor(async () => {
      await act(() =>
        backend.emit('pack-changed', {
          packId: backend.callsOf('capture_get')[0]?.args.packId,
          areas: ['configs'],
          external: true,
        }),
      );
      await done();
    });
  }

  it('config marcada que vira conflito depois de um CAPTURE_STALE fica "Manter a do pack"', async () => {
    let capture = plain();
    let stale = true;
    const { backend, url } = setup(() => capture, {
      capture_texts: () => textsOf('a = 2\n', 'pack-novo'),
      capture_apply: () => {
        if (!stale) return applied();
        stale = false;
        capture = conflicted('pack-novo');
        return ipcError(
          makeAppError({ domain: 'app', code: 'CAPTURE_STALE' }, { params: { path: PATH } }),
        );
      },
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(
      within(block).getByRole('button', { name: 'Trazer 2 selecionados para o pack' }),
    );
    const choices = await within(block).findByRole('group', { name: `O que fazer com ${PATH}` });
    expect(within(choices).getByRole('radio', { name: /Manter a do pack/ })).toHaveProperty(
      'checked',
      true,
    );
    await user.click(await within(block).findByRole('button', { name: /^Trazer 1 selecionado/ }));
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(2);
    });
    expect(requestOf(backend.callsOf('capture_apply')[1]?.args).files).toEqual([
      { path: OTHER, resolution: { kind: 'take' }, expectedPackSha256: `pack-${OTHER}` },
    ]);
  });

  it('"Decidir depois", editar a config no pack e voltar: "Trazer" não sobrescreve a edição', async () => {
    let capture = plain();
    const { backend, url } = setup(() => capture, {
      capture_texts: () => textsOf('a = 2\n', 'pack-novo'),
      capture_apply: applied,
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(within(block).getByRole('button', { name: 'Decidir depois' }));
    // Só depois de Mods abrir a revisão saiu da tela (o aviso aparece antes, com a rota nova).
    await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
    const alert = await within(header()).findByRole('button', {
      name: 'Mudanças do teste para revisar',
    });
    capture = conflicted('pack-novo');
    await user.click(alert);
    await screen.findByRole('group', { name: `O que fazer com ${PATH}` });
    await user.click(screen.getByRole('button', { name: /^Trazer .*selecionados? para o pack$/ }));
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(
      requestOf(backend.callsOf('capture_apply')[0]?.args).files.map((file) => file.path),
    ).toEqual([OTHER]);
  });

  it('texto combinado à mão não vale para outra versão do pack: avisa e deixa reabrir', async () => {
    let capture = conflicted('pack-1');
    let texts = textsOf('a = 2\n', 'pack-1');
    const { backend, url } = setup(() => capture, {
      capture_texts: () => texts,
      capture_apply: applied,
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    await waitFor(() => {
      expect(edit).toHaveProperty('disabled', false);
    });
    await user.click(edit);
    await user.click(await screen.findByRole('button', { name: 'Usar este texto' }));
    expect(
      await within(block).findByRole('button', { name: 'Trazer 2 selecionados para o pack' }),
    ).toBeDefined();

    capture = conflicted('pack-2');
    texts = textsOf('a = 9\n', 'pack-2');
    await externalChange(backend, async () => {
      expect((await within(block).findAllByText('a = 9')).length).toBeGreaterThan(0);
    });
    // A escolha volta a "Manter a do pack" e o texto antigo sai do pedido.
    expect(within(block).getByRole('radio', { name: /Manter a do pack/ })).toHaveProperty(
      'checked',
      true,
    );
    expect(
      within(block).getByRole('button', { name: 'Trazer 1 selecionado para o pack' }),
    ).toBeDefined();

    // O texto não some sem aviso: dá para reabrir, conferir com o pack de agora e usar.
    expect(
      within(block).getByText(/^O arquivo mudou no pack depois que você combinou/),
    ).toBeDefined();
    await user.click(within(block).getByRole('button', { name: 'Abrir o texto combinado antes' }));
    const editor = await screen.findByRole('dialog', { name: `Editar e combinar: ${PATH}` });
    expect(within(editor).getByText(/^Este é o texto que você combinou antes/)).toBeDefined();
    expect(within(editor).getByText('O que este texto muda no pack de agora')).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
    await user.click(within(editor).getByRole('button', { name: 'Usar este texto' }));
    await user.click(
      await within(block).findByRole('button', { name: 'Trazer 2 selecionados para o pack' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(requestOf(backend.callsOf('capture_apply')[0]?.args).files[0]).toEqual({
      path: PATH,
      resolution: { kind: 'edited', text: 'a = 2\n' },
      expectedPackSha256: 'pack-2',
    });
  });

  it('o texto combinado antes abre com o próprio fim de linha, mesmo que o do pack mude', async () => {
    let capture = conflicted('pack-1');
    let texts = textsOf('a = 2\nb = 1\n', 'pack-1');
    const { backend, url } = setup(() => capture, { capture_texts: () => texts });
    const user = userEvent.setup();
    const block = await openResult(url);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    await waitFor(() => {
      expect(edit).toHaveProperty('disabled', false);
    });
    await user.click(edit);
    await user.click(await screen.findByRole('button', { name: 'Usar este texto' }));

    capture = conflicted('pack-2');
    texts = { ...textsOf('a = 9\r\nb = 1\r\n', 'pack-2'), lineEnding: '\r\n' };
    await externalChange(backend, async () => {
      expect((await within(block).findAllByText('a = 9')).length).toBeGreaterThan(0);
    });
    await user.click(within(block).getByRole('button', { name: 'Abrir o texto combinado antes' }));
    const dialog = await screen.findByRole('dialog', { name: `Editar e combinar: ${PATH}` });
    await mergeView(dialog);
    expect(dialog.querySelectorAll('.cm-line')).toHaveLength(3);
  });

  it('depois de combinar, o arquivo do pack deixa de ser texto: não dá para reabrir o editor', async () => {
    let capture = conflicted('pack-1');
    let texts: Record<string, string | null> = textsOf('a = 2\n', 'pack-1');
    const { backend, url } = setup(() => capture, { capture_texts: () => texts });
    const user = userEvent.setup();
    const block = await openResult(url);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    await waitFor(() => {
      expect(edit).toHaveProperty('disabled', false);
    });
    await user.click(edit);
    await user.click(await screen.findByRole('button', { name: 'Usar este texto' }));
    const reopen = await within(block).findByRole('button', { name: 'Abrir o editor de novo' });
    expect(reopen).toHaveProperty('disabled', false);

    // Os textos relidos já dizem que não é texto, mas a captura ainda é a de antes.
    texts = { ...texts, pack: null, packSha256: 'pack-2' };
    await externalChange(backend, () => {
      expect(edit).toHaveProperty('disabled', true);
    });
    expect(within(block).getByRole('button', { name: 'Abrir o editor de novo' })).toHaveProperty(
      'disabled',
      true,
    );

    // Com a captura nova, a combinação deixa de valer e também não reabre.
    capture = conflicted('pack-2');
    await externalChange(backend, () => {
      expect(
        within(block).getByRole('button', { name: 'Abrir o texto combinado antes' }),
      ).toHaveProperty('disabled', true);
    });
    expect(
      within(block).getByText(/essa combinação não vale mais\. O arquivo não é texto agora/),
    ).toBeDefined();
  });

  it('o pack muda com o editor aberto: o texto feito sobre a versão antiga não é aceito', async () => {
    let capture = conflicted('pack-1');
    let texts = textsOf('a = 2\n', 'pack-1');
    const { backend, url } = setup(() => capture, {
      capture_texts: () => texts,
      capture_apply: applied,
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    const edit = within(block).getByRole('radio', { name: /Editar e combinar/ });
    await waitFor(() => {
      expect(edit).toHaveProperty('disabled', false);
    });
    await user.click(edit);
    const use = await screen.findByRole('button', { name: 'Usar este texto' });
    capture = conflicted('pack-2');
    texts = textsOf('a = 9\n', 'pack-2');
    await externalChange(backend, async () => {
      expect((await within(block).findAllByText('a = 9')).length).toBeGreaterThan(0);
    });
    await user.click(use);
    await user.click(await within(block).findByRole('button', { name: /^Trazer .*para o pack$/ }));
    await waitFor(() => {
      expect(backend.callsOf('capture_apply')).toHaveLength(1);
    });
    expect(
      requestOf(backend.callsOf('capture_apply')[0]?.args).files.map((file) => file.path),
    ).toEqual([OTHER]);
    expect(
      within(block).getByText(/^O arquivo mudou no pack depois que você combinou/),
    ).toBeDefined();
  });
});

describe('mods colocados à mão (CA-T15-04)', () => {
  it('nunca têm caixa de marcar: o reconhecido oferece adicionar pelo caminho normal', async () => {
    const shader = fileView({
      path: 'shaderpacks/BSL.zip',
      group: 'resource',
      change: 'added',
      selected: false,
      packPath: null,
      values: [],
      text: false,
      managed: false,
    });
    const capture = makeCapture();
    const { backend, url } = setup(() => ({ ...capture, files: [...capture.files, shader] }), {
      add_plan: () => ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' })),
    });
    const user = userEvent.setup();
    const block = await openResult(url);
    const group = within(block)
      .getByText('Mods colocados ou tirados à mão na pasta da instância')
      .closest('section');
    if (!group) throw new Error('grupo dos mods ausente');
    expect(within(group).queryByRole('checkbox')).toBeNull();
    expect(within(group).queryByText(/BSL\.zip/)).toBeNull();
    // Resource packs e shaders no grupo deles, com o título deles.
    const resources = within(block).getByText('Resource packs e shaders novos').closest('section');
    if (!resources) throw new Error('grupo dos resource packs ausente');
    expect(within(resources).getAllByText(/BSL\.zip/).length).toBeGreaterThan(0);
    expect(within(resources).queryByRole('checkbox')).toBeNull();
    expect(
      await within(block).findByText(
        'jei-1.20.1-forge-15.20.0.112.jar é Just Enough Items 15.20.0.112, do Modrinth. O arquivo não é copiado.',
      ),
    ).toBeDefined();
    expect(
      within(block).getByText(
        'desconhecido.jar não foi reconhecido no Modrinth nem na CurseForge. O arquivo não é copiado; para levar ao pack, procure o mod em Adicionar.',
      ),
    ).toBeDefined();
    await user.click(
      within(block).getByRole('button', { name: 'Adicionar ao pack pelo Modrinth' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('add_plan')).toHaveLength(1);
    });
    expect(backend.callsOf('add_plan')[0]?.args.request).toEqual({
      items: [{ source: 'modrinth', projectId: 'u6dRKJwZ', versionId: 'abc123' }],
    });
    // Trazer nunca leva o jar.
    const request = backend.callsOf('capture_apply');
    expect(request).toHaveLength(0);
  });
});

describe('aviso do cabeçalho e testar de novo (T15 "Ações")', () => {
  it('"Mudanças do teste para revisar" no cabeçalho leva ao resultado do teste', async () => {
    const { url } = setup(() => makeCapture());
    renderApp(url);
    const alert = await within(
      await screen.findByRole('banner', { name: 'Pack aberto' }),
    ).findByRole('button', { name: 'Mudanças do teste para revisar' });
    await userEvent.setup().click(alert);
    expect(
      await screen.findByRole('region', { name: 'O que mudou durante o teste' }),
    ).toBeDefined();
    // Na tela do teste o aviso some (a revisão está ali).
    expect(
      within(header()).queryByRole('button', { name: 'Mudanças do teste para revisar' }),
    ).toBeNull();
  });

  it('"Decidir depois" vai para Mods e o cabeçalho passa a avisar', async () => {
    const { url } = setup(() => makeCapture());
    const user = userEvent.setup();
    const block = await openResult(url);
    await user.click(within(block).getByRole('button', { name: 'Decidir depois' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Mods' })).toBeDefined();
    expect(
      await within(header()).findByRole('button', { name: 'Mudanças do teste para revisar' }),
    ).toBeDefined();
  });

  it('sem mudanças para revisar, o cabeçalho não avisa', async () => {
    const { backend, url } = setup(() => makeCapture({ needsReview: false }));
    renderApp(url);
    await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
    await waitFor(() => {
      expect(backend.callsOf('capture_get').length).toBeGreaterThanOrEqual(1);
    });
    expect(
      within(header()).queryByRole('button', { name: 'Mudanças do teste para revisar' }),
    ).toBeNull();
  });

  it('Testar com mudanças não revisadas pergunta; "Descartar e testar" descarta e testa', async () => {
    let pending = true;
    const { backend, url } = setup(() => makeCapture(), {
      test_start: () =>
        pending
          ? ipcError(
              makeAppError(
                { domain: 'app', code: 'TEST_CAPTURE_PENDING' },
                { params: { sessionId: SESSION } },
              ),
            )
          : makeSession({ id: 'novo' }),
      capture_discard: () => {
        pending = false;
        return 1;
      },
    });
    renderApp(url);
    await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    expect(
      await screen.findByRole('heading', {
        level: 1,
        name: 'Mudanças do último teste para revisar',
      }),
    ).toBeDefined();
    expect(screen.getByRole('button', { name: 'Revisar agora' })).toBeDefined();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
    await user.click(screen.getByRole('button', { name: 'Descartar e testar' }));
    await waitFor(() => {
      expect(backend.callsOf('test_start')).toHaveLength(2);
    });
    expect(backend.callsOf('capture_discard')[0]?.args).toMatchObject({ sessionId: SESSION });
    expect((backend.callsOf('test_start')[1]?.args.request as TestRequest).mode).toBe('normal');
  });

  it('"Revisar agora" abre o resultado do teste com as mudanças', async () => {
    const { url } = setup(() => makeCapture(), {
      test_start: () =>
        ipcError(
          makeAppError(
            { domain: 'app', code: 'TEST_CAPTURE_PENDING' },
            { params: { sessionId: SESSION } },
          ),
        ),
    });
    renderApp(url);
    await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    await user.click(await screen.findByRole('button', { name: 'Revisar agora' }));
    expect(
      await screen.findByRole('region', { name: 'O que mudou durante o teste' }),
    ).toBeDefined();
    expect(
      screen.queryByRole('heading', { level: 1, name: 'Mudanças do último teste para revisar' }),
    ).toBeNull();
  });
});

describe('arquivo que não pôde ser lido quando o jogo fechou (pa-25)', () => {
  it('avisa quais ficaram de fora, com o resto da lista na tela', async () => {
    const { url } = setup(() =>
      makeCapture({
        unreadable: ['config/a.toml', 'config/b.toml', 'config/c.toml', 'mods/d.jar', 'mods/e.jar'],
      }),
    );
    const block = await openResult(url);
    expect(within(block).getByText(/^Durante o teste, 6 arquivos mudaram/)).toBeDefined();
    expect(
      screen.getByText(
        /^5 arquivos podem ter mudado, mas não puderam ser lidos quando o jogo fechou: config\/a\.toml, config\/b\.toml, config\/c\.toml e mais 2\./,
      ),
    ).toBeDefined();
  });

  it('não diz que nada mudou quando só há arquivo que não pôde ser lido', async () => {
    const { url } = setup(() =>
      makeCapture({ files: [], needsReview: false, unreadable: ['config/a.toml'] }),
    );
    renderApp(`${url}/teste`);
    expect(
      await screen.findByText(
        /^1 arquivo pode ter mudado, mas não pôde ser lido quando o jogo fechou: config\/a\.toml\. /,
        undefined,
        { timeout: 10_000 },
      ),
    ).toBeDefined();
    expect(screen.queryByText(/nada mudou/)).toBeNull();
  });

  it('o aviso some depois que as mudanças são revisadas', async () => {
    const { url } = setup(() =>
      makeCapture({
        status: { kind: 'applied', count: 1 },
        needsReview: false,
        unreadable: ['config/a.toml'],
      }),
    );
    renderApp(`${url}/teste`);
    expect(
      await screen.findByText(/^Mudanças deste teste revisadas/, undefined, { timeout: 10_000 }),
    ).toBeDefined();
    expect(screen.queryByText(/não pôde ser lido/)).toBeNull();
  });
});
