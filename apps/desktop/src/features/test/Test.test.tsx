/**
 * Testar (SPEC T13) no app inteiro com o backend simulado: botão do cabeçalho e seus estados,
 * menu ▾, tela do teste (preparação, jogo aberto, resultado), sessões anteriores, um jogo por
 * vez e fechar o Warden com o jogo aberto. Os critérios estão no nome de cada teste.
 */
import {
  RouterProvider,
  createMemoryHistory,
  createRootRoute,
  createRouter,
} from '@tanstack/react-router';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Profiler } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type {
  GameState,
  OperationEvent,
  PackId,
  QuitPhase,
  TestRequest,
  TestSessionSummary,
} from '../../lib/ipc/bindings';
import { deferred, ipcError, type Handler } from '../../test/backend';
import { makeAppError } from '../../test/factories';
import { renderApp, renderWithProviders } from '../../test/render';
import { axePage } from '../../test/axe';
import * as closing from '../configs/closing';
import { makeTestSettingsView } from '../pack-editor/editor.fixtures';
import { editorBackend } from '../pack-editor/testing';
import { applyEvent, useTestStore } from './store';
import { TestButton } from './TestButton';
import {
  gameLine,
  makeGame,
  makeSession,
  makeSessionView,
  makeTestWorld,
  sendOnChannel,
  wardenLine,
} from './test.fixtures';

/**
 * O jsdom não mede elementos: o console virtualizado precisa da altura do log (600 px) e das
 * linhas (20 px), como no teste do próprio console.
 */
beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    if (this.classList.contains('console__log')) return 600;
    return this.classList.contains('console__line') ? 20 : 0;
  });
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.classList.contains('console__log') ? 1000 : 0;
  });
});

afterEach(() => {
  useTestStore.setState({ game: null, runs: {}, packChanged: {} });
  vi.restoreAllMocks();
});

async function openPack(url: string) {
  renderApp(url);
  await screen.findByRole('heading', { level: 1, name: 'Mods' }, { timeout: 10_000 });
}

/** Backend do pack com um jogo dele já aberto (ou em preparação) no Warden. */
function withGame(state: GameState['state'], handlers: Record<string, Handler> = {}) {
  let packId = '' as PackId;
  const setup = editorBackend({
    handlers: { test_game_state: () => makeGame(packId, state), ...handlers },
  });
  packId = setup.row.id;
  return setup;
}

function header() {
  return screen.getByRole('banner', { name: 'Pack aberto' });
}

describe('botão Testar do cabeçalho (CA-T13-08)', () => {
  it('preparando: mostra "Testando… ver progresso" e, a partir de Mods, leva às etapas do teste', async () => {
    const { url } = withGame('preparing');
    await openPack(url);
    const button = await within(header()).findByRole('button', {
      name: 'Testando… ver progresso',
    });
    await userEvent.setup().click(button);
    expect(await screen.findByRole('heading', { level: 1, name: 'Testando o pack' })).toBeDefined();
    expect(screen.getByRole('list', { name: 'Etapas do teste' })).toBeDefined();
    expect(screen.getByText('Preparar o Minecraft')).toBeDefined();
    expect(screen.getByText('Copiar o pack para o teste')).toBeDefined();
    expect(screen.getByText('Abrir o jogo')).toBeDefined();
  });

  it('jogo aberto: mostra "Jogo aberto: ver teste" e leva ao console ao vivo', async () => {
    const { url } = withGame('running', {
      test_live_console: () => [
        wardenLine('console.abrindo', {
          jogo: '1.20.1 Forge 47.3.0',
          java: '17',
          memoriaMb: '6144',
        }),
        gameLine('Ação no carregamento do mundo', { seq: 1 }),
      ],
    });
    await openPack(url);
    const button = await within(header()).findByRole('button', { name: 'Jogo aberto: ver teste' });
    await userEvent.setup().click(button);
    expect(await screen.findByRole('heading', { level: 1, name: 'Jogo aberto' })).toBeDefined();
    expect(await screen.findByText('Ação no carregamento do mundo')).toBeDefined();
    expect(
      screen.getByText('Abrindo o jogo: 1.20.1 Forge 47.3.0, Java 17, 6 GB de memória.'),
    ).toBeDefined();
  });

  it('linhas novas no console, com o jogo já aberto, não desenham o cabeçalho de novo', async () => {
    const { row } = withGame('running');
    act(() => {
      useTestStore.getState().adoptLiveConsole(row.id, []);
    });
    const onRender = vi.fn();
    const router = createRouter({
      routeTree: createRootRoute({
        component: () => (
          <Profiler id="testar" onRender={onRender}>
            <TestButton packId={row.id} pack={row} />
          </Profiler>
        ),
      }),
      history: createMemoryHistory({ initialEntries: ['/'] }),
    });
    renderWithProviders(<RouterProvider router={router} />);
    const send = (event: OperationEvent) => {
      act(() => {
        useTestStore.setState((store) => {
          const run = store.runs[row.id];
          return run ? { runs: { ...store.runs, [row.id]: applyEvent(run, event) } } : {};
        });
      });
    };
    send({ type: 'console', lines: [gameLine('Primeira', { seq: 1 })] });
    await screen.findByRole('button', { name: 'Jogo aberto: ver teste' });
    onRender.mockClear();

    for (let seq = 2; seq <= 21; seq += 1) {
      send({ type: 'console', lines: [gameLine('Mais uma', { seq })] });
    }
    expect(useTestStore.getState().runs[row.id]?.lines).toHaveLength(21);
    expect(onRender).not.toHaveBeenCalled();
  });

  it('"Ver último teste" no menu ▾ abre o resultado da última sessão, com "Por que travou" (CA-T13-06)', async () => {
    const crashed = makeSession({
      outcome: 'crashed',
      exitCode: 255,
      durationMs: 48_000,
      crashReports: ['crash-reports/crash-2026-10-07_14.20.48-client.txt'],
    });
    const { backend, url } = editorBackend({
      handlers: {
        test_sessions_list: () => [crashed],
        test_session_get: () =>
          makeSessionView(crashed, [
            gameLine('Missing or unsupported mandatory dependencies', { level: 'error' }),
          ]),
        test_artifact_open: () => null,
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    const item = await screen.findByRole('menuitem', { name: /Ver último teste/ });
    expect(item.textContent).toContain('travou');
    await user.click(item);

    expect(await screen.findByRole('heading', { level: 1, name: 'O jogo travou' })).toBeDefined();
    const why = screen.getByRole('region', { name: 'Por que travou' });
    expect(within(why).getByText('O jogo fechou com o código 255 depois de 48 s.')).toBeDefined();
    expect(within(why).getByText('Missing or unsupported mandatory dependencies')).toBeDefined();
    await user.click(within(why).getByRole('button', { name: 'Abrir crash report' }));
    expect(backend.callsOf('test_artifact_open')[0]?.args).toMatchObject({
      sessionId: crashed.id,
      path: crashed.crashReports[0],
    });
    // A sessão aparece em Testes anteriores, marcada.
    const table = screen.getByRole('table');
    expect(within(table).getByText('travou')).toBeDefined();
  });

  it('teste guardado com o log cortado: o console avisa onde está o log completo (A-01)', async () => {
    const ended = makeSession({ outcome: 'closedNormally', exitCode: 0 });
    const { url } = editorBackend({
      handlers: {
        test_sessions_list: () => [ended],
        test_session_get: () => ({
          ...makeSessionView(ended, [wardenLine('launch.starting', { version: '1.20.1' })]),
          truncated: true,
        }),
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    await user.click(await screen.findByRole('menuitem', { name: /Ver último teste/ }));
    await user.click(await screen.findByRole('button', { name: 'Ver console' }));
    // Sem "…." no fim da frase (revisão de textos da A-01).
    expect(
      screen.getByText(
        'Mostrando as últimas 50.000 linhas. Salvar em arquivo… grava o log completo.',
      ),
    ).toBeDefined();
  });
});

describe('fluxo do teste', () => {
  it('Testar começa o teste: etapas com progresso, console ao vivo e o resultado ao fechar; axe', async () => {
    const finished = deferred<TestSessionSummary>();
    let channel: unknown = null;
    const { backend, url } = editorBackend({
      handlers: {
        test_start: (args) => {
          channel = args.onEvent;
          return finished.promise;
        },
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Testando o pack' })).toBeDefined();
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      mode: 'normal',
      profile: null,
      replaceInstanceChanges: false,
    } satisfies TestRequest);
    expect(within(header()).getByRole('button', { name: 'Testando… ver progresso' })).toBeDefined();

    const stages: OperationEvent[] = [
      { type: 'started', operationId: '01J9ZQ0000000000000000000A', kind: 'test.start' },
      { type: 'stage', stage: 'launcher.download', labelKey: 'launcher.download' },
      { type: 'progress', current: 812, total: 2140, unit: 'items' },
    ];
    act(() => {
      sendOnChannel(channel, stages);
    });
    expect(await screen.findByText('Baixando os arquivos do jogo')).toBeDefined();
    expect(screen.getByText('812 de 2.140')).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();

    act(() => {
      sendOnChannel(channel, [
        { type: 'stage', stage: 'syncPack', labelKey: 'test.stage.syncPack' },
        { type: 'stage', stage: 'test.launch', labelKey: 'teste:etapa.abrir' },
        {
          type: 'console',
          lines: [gameLine('[Render thread/INFO]: Setting user: Jogador', { seq: 0 })],
        },
      ]);
    });
    expect(await screen.findByRole('heading', { level: 1, name: 'Jogo aberto' })).toBeDefined();
    expect(screen.getByText('[Render thread/INFO]: Setting user: Jogador')).toBeDefined();

    await act(async () => {
      finished.resolve(makeSession({ outcome: 'closedNormally', durationMs: 102_000 }));
      await Promise.resolve();
    });
    expect(
      await screen.findByRole('heading', { level: 1, name: 'O jogo fechou normalmente' }),
    ).toBeDefined();
    expect(screen.getByText(/1 min 42 s de jogo/)).toBeDefined();
    expect(within(header()).getByRole('button', { name: 'Testar' })).toBeDefined();
  });

  it('Parar jogo pede confirmação e chama test_stop', async () => {
    const setup = withGame('running', { test_stop: () => null });
    renderApp(`${setup.url}/teste`);
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Parar jogo' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Parar o jogo?' });
    expect(
      within(dialog).getByText('O progresso não salvo do mundo de teste pode ser perdido.'),
    ).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Parar jogo' }));
    await waitFor(() => {
      expect(setup.backend.callsOf('test_stop')).toHaveLength(1);
    });
  });

  it('o jogo travou com a janela do Crash Assistant aberta: avisa e Parar jogo termina sem perguntar', async () => {
    const finished = deferred<TestSessionSummary>();
    let channel: unknown;
    const { backend, url } = editorBackend({
      handlers: {
        test_start: (args) => {
          channel = args.onEvent;
          return finished.promise;
        },
        test_stop: () => null,
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    await screen.findByRole('heading', { level: 1, name: 'Testando o pack' });
    act(() => {
      sendOnChannel(channel, [
        { type: 'stage', stage: 'test.launch', labelKey: 'teste:etapa.abrir' },
        { type: 'console', lines: [gameLine('última linha', { seq: 0 })] },
      ]);
    });
    await screen.findByRole('heading', { level: 1, name: 'Jogo aberto' });
    act(() => {
      sendOnChannel(channel, [
        { type: 'stage', stage: 'test.windowOpen', labelKey: 'teste:etapa.janelaAberta' },
      ]);
    });
    expect(
      await screen.findByRole('heading', { level: 1, name: 'O jogo travou e fechou' }),
    ).toBeDefined();
    expect(screen.getByText(/feche essa janela ou clique em Parar jogo\.$/)).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Parar jogo' }));
    await waitFor(() => {
      expect(backend.callsOf('test_stop')).toHaveLength(1);
    });
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('arquivos do pack mudados na instância: lista e "Substituir e testar" repete com a substituição', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        test_start: ({ request }) => {
          if ((request as TestRequest).replaceInstanceChanges) {
            return makeSession();
          }
          return ipcError(
            makeAppError(
              { domain: 'app', code: 'TEST_INSTANCE_CHANGED' },
              { params: { count: '2', files: 'config/a.toml\noptions.txt' } },
            ),
          );
        },
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    expect(
      await screen.findByRole('heading', {
        name: '2 arquivos do pack mudaram na instância de teste',
      }),
    ).toBeDefined();
    expect(screen.getByText('config/a.toml')).toBeDefined();
    expect(screen.getByText('options.txt')).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Substituir e testar' }));
    await waitFor(() => {
      expect(backend.callsOf('test_start')).toHaveLength(2);
    });
    expect(
      (backend.callsOf('test_start')[1]?.args.request as TestRequest).replaceInstanceChanges,
    ).toBe(true);
    expect(
      await screen.findByRole('heading', { level: 1, name: 'O jogo fechou normalmente' }),
    ).toBeDefined();
  });

  it('um jogo por vez: com o jogo de outro pack aberto, Testar avisa e oferece ir para o teste dele', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        test_game_state: () =>
          makeGame('01J9ZQ0000000000000000OUTRO', 'running', { packName: 'Outro Pack' }),
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await waitFor(() => {
      expect(backend.callsOf('test_game_state').length).toBeGreaterThan(0);
    });
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'O Outro Pack está com o jogo aberto',
    });
    expect(backend.callsOf('test_start')).toHaveLength(0);
    expect(within(dialog).getByRole('button', { name: 'Ir para o teste' })).toBeDefined();
  });

  it('o pack mudou com o jogo aberto: o cabeçalho avisa que vale no próximo teste', async () => {
    const setup = withGame('running');
    await openPack(setup.url);
    await within(header()).findByRole('button', { name: 'Jogo aberto: ver teste' });
    await act(async () => {
      await setup.backend.emit('pack-changed', { packId: setup.row.id, areas: ['inventory'] });
    });
    expect(
      await within(header()).findByRole('button', {
        name: 'O pack mudou desde o início do teste; as mudanças valem no próximo teste.',
      }),
    ).toBeDefined();
  });
});

describe('menu ▾ e instância de teste', () => {
  it('grupos do menu e "Apagar mundos de teste…" lista e apaga os mundos', async () => {
    const { backend, url } = editorBackend({
      handlers: {
        pack_test_settings_get: () =>
          makeTestSettingsView({ instanceExists: true, hasWorlds: true }),
        instance_worlds_list: () => [makeTestWorld('Mundo de teste'), makeTestWorld('Outro mundo')],
        instance_delete_worlds: () => 2,
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    const menu = await screen.findByRole('menu');
    expect(within(menu).getByText('Perfil do teste')).toBeDefined();
    expect(within(menu).getByText('Instância de teste')).toBeDefined();
    expect(
      within(menu).getByRole('menuitem', { name: /Ajustes do teste neste computador/ }),
    ).toBeDefined();
    expect(
      within(menu).getByRole('menuitem', { name: /Recriar instância de teste/ }),
    ).toBeDefined();
    await user.click(await within(menu).findByRole('menuitem', { name: /Apagar mundos de teste/ }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Apagar mundos de teste?' });
    expect(await within(dialog).findByText('Mundo de teste')).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Apagar 2 mundos' }));
    await waitFor(() => {
      expect(backend.callsOf('instance_delete_worlds')).toHaveLength(1);
    });
    expect(await screen.findByText('2 mundos de teste apagados.')).toBeDefined();
  });

  it('"Recriar instância de teste…" diz o que fica e o que some, e guarda os mundos', async () => {
    const { url, backend, row } = editorBackend({
      handlers: {
        pack_test_settings_get: () =>
          makeTestSettingsView({ instanceExists: true, hasWorlds: true }),
        instance_recreate: () => null,
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    const item = await screen.findByRole('menuitem', { name: /Recriar instância de teste/ });
    await waitFor(() => {
      expect(item.getAttribute('aria-disabled')).not.toBe('true');
    });
    await user.click(item);
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Recriar a instância de teste?',
    });
    expect(dialog.textContent).toContain(
      'O histórico de testes, travamentos e buscas do culpado e a escolha dos mods opcionais ficam.',
    );
    expect(dialog.textContent).toContain(
      'Somem as mudanças do teste que você não trouxe para o pack, as capturas de tela feitas no teste e a busca do culpado pausada, se houver.',
    );
    const keep = await within(dialog).findByRole<HTMLInputElement>('checkbox', {
      name: /Manter os mundos de teste/,
    });
    expect(keep.checked).toBe(true);
    expect(dialog.textContent).toContain('Vale também para o mundo do teste com servidor.');
    await user.click(within(dialog).getByRole('button', { name: 'Recriar instância' }));
    await waitFor(() => {
      expect(backend.callsOf('instance_recreate')).toHaveLength(1);
    });
    expect(backend.callsOf('instance_recreate')[0]?.args).toEqual({
      packId: row.id,
      keepWorlds: true,
    });
  });

  it('sem instância, as ações da instância ficam indisponíveis e dizem por quê', async () => {
    const { url } = editorBackend();
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    const reveal = await screen.findByRole('menuitem', {
      name: /Abrir pasta da instância de teste/,
    });
    await waitFor(() => {
      expect(reveal.getAttribute('aria-disabled')).toBe('true');
    });
    expect(reveal.textContent).toContain('Ainda não existe');
    expect(
      screen.getByRole('menuitem', { name: /Ver último teste/ }).getAttribute('aria-disabled'),
    ).toBe('true');
  });
});

describe('fechar o Warden com o jogo aberto (CA-T13-07, interface)', () => {
  it('pergunta antes e, ao confirmar, chama test_quit_app', async () => {
    const setup = withGame('running', { test_quit_app: () => null });
    await openPack(setup.url);
    await act(async () => {
      await setup.backend.emit('game-quit-requested', {
        game: makeGame(setup.row.id, 'running'),
      });
    });
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Fechar o Warden com o jogo aberto?',
    });
    expect(dialog.textContent).toContain('Vale Sereno');
    await userEvent
      .setup()
      .click(within(dialog).getByRole('button', { name: 'Fechar o jogo e o Warden' }));
    await waitFor(() => {
      expect(setup.backend.callsOf('test_quit_app')).toHaveLength(1);
    });
  });
});

describe('tela do teste sem testes', () => {
  it('pack nunca testado: explica e oferece Testar', async () => {
    const { url } = editorBackend();
    renderApp(`${url}/teste`);
    expect(
      await screen.findByRole('heading', { name: 'Este pack ainda não foi testado' }),
    ).toBeDefined();
    expect(
      screen.getByText('Os testes deste pack aparecem aqui depois do primeiro.'),
    ).toBeDefined();
  });
});

describe('tela do teste quando não dá para ler os dados', () => {
  it('falha ao ler os testes gravados: mostra o erro uma vez, sem dizer que o pack nunca foi testado; tentar de novo lê outra vez', async () => {
    let broken = true;
    const { url } = editorBackend({
      handlers: {
        test_sessions_list: () => (broken ? ipcError(makeAppError()) : []),
      },
    });
    renderApp(`${url}/teste`);
    expect(
      (await screen.findAllByText('Não foi possível ler os testes anteriores.')).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText('Este pack ainda não foi testado')).toBeNull();
    // Um painel só: `getByRole` reprova com dois.
    const retry = screen.getByRole('button', { name: 'Tentar de novo' });

    broken = false;
    await userEvent.setup().click(retry);
    expect(
      await screen.findByRole('heading', { name: 'Este pack ainda não foi testado' }),
    ).toBeDefined();
    expect(screen.queryByText('Não foi possível ler os testes anteriores.')).toBeNull();
  });

  it('a releitura falha com a sessão já na tela: a sessão continua', async () => {
    const session = makeSession();
    let broken = false;
    const { backend, row, url } = editorBackend({
      handlers: {
        test_sessions_list: () => (broken ? ipcError(makeAppError()) : [session]),
        test_session_get: () => makeSessionView(session),
      },
    });
    renderApp(`${url}/teste`);
    await screen.findByRole('heading', { level: 1, name: 'O jogo fechou normalmente' });
    broken = true;
    await act(async () => {
      await backend.emit('game-state', makeGame(row.id, 'exited'));
    });
    expect(await screen.findByText('Não foi possível ler os testes anteriores.')).toBeDefined();
    expect(
      screen.getByRole('heading', { level: 1, name: 'O jogo fechou normalmente' }),
    ).toBeDefined();
  });

  it('falha ao escolher o Java: "Este teste" diz que não conseguiu, em vez de esperar para sempre', async () => {
    const { url } = withGame('preparing', { java_choice: () => ipcError(makeAppError()) });
    renderApp(`${url}/teste`);
    const panel = await screen.findByRole('complementary', { name: 'Este teste' });
    expect(await within(panel).findByText('Não foi possível descobrir')).toBeDefined();
  });
});

describe('busca do culpado em andamento', () => {
  it('abrir uma sessão gravada mostra o resultado dela, sem inventar um teste em preparação', async () => {
    const session = makeSession();
    const { backend, row, url } = withGame('bisecting', {
      test_sessions_list: () => [session],
      test_session_get: () => makeSessionView(session),
      test_live_console: () => [],
    });
    renderApp(`${url}/teste?sessao=${session.id}`);
    await screen.findByRole('button', { name: /Buscando o culpado/ }, { timeout: 10_000 });
    expect(
      await screen.findByRole('heading', { level: 1, name: 'O jogo fechou normalmente' }),
    ).toBeDefined();
    expect(backend.callsOf('test_live_console')).toHaveLength(0);
    expect(useTestStore.getState().runs[row.id]).toBeUndefined();
    expect(screen.queryByRole('button', { name: 'Cancelar' })).toBeNull();
  });

  it('linhas de console que chegam depois de a busca começar não viram um teste', () => {
    const packId = '01J9ZQ0000000000000000BUSCA' as PackId;
    useTestStore.setState({ game: makeGame(packId, 'bisecting') });
    useTestStore.getState().adoptLiveConsole(packId, []);
    expect(useTestStore.getState().runs[packId]).toBeUndefined();
  });

  it('o aviso "O pack mudou" do cabeçalho leva à tela da busca', async () => {
    const setup = withGame('bisecting', { bisect_get: () => null });
    await openPack(setup.url);
    await within(header()).findByRole('button', { name: /Buscando o culpado/ });
    await act(async () => {
      await setup.backend.emit('pack-changed', { packId: setup.row.id, areas: ['inventory'] });
    });
    await userEvent
      .setup()
      .click(await within(header()).findByRole('button', { name: /O pack mudou desde/ }));
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Buscando o mod culpado' }),
    ).toBeDefined();
  });

  it('teste recusado porque a busca está aberta: "Ir para o teste" leva à tela da busca', async () => {
    let packId = '';
    const { backend, row, url } = editorBackend({
      handlers: {
        bisect_get: () => null,
        test_start: () =>
          ipcError(
            makeAppError(
              { domain: 'app', code: 'GAME_ALREADY_RUNNING' },
              { params: { packId, packName: 'Vale Sereno' } },
            ),
          ),
      },
    });
    packId = row.id;
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Testar' }));
    const go = await screen.findByRole('button', { name: 'Ir para o teste' });
    await act(async () => {
      await backend.emit('game-state', makeGame(row.id, 'bisecting'));
    });
    await user.click(go);
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Buscando o mod culpado' }),
    ).toBeDefined();
  });
});

describe('fechar o Warden durante uma gravação (CA-T13-17, interface)', () => {
  const texts = {
    writing: 'Terminando de gravar o pack',
    stopping: 'Parando as tarefas em andamento',
    overdue: 'Fechar o Warden durante a gravação?',
  };

  async function openWaiting(handlers: Record<string, Handler> = {}) {
    const setup = withGame('running', handlers);
    await openPack(setup.url);
    const phase = (name: QuitPhase) =>
      act(async () => {
        await setup.backend.emit('quit-waiting', { phase: name });
      });
    return { ...setup, phase };
  }

  it('avisa que está terminando, sem botão nem Esc que esconda, e some quando a espera acaba', async () => {
    const { phase } = await openWaiting();
    await phase('stopping');
    await screen.findByRole('alertdialog', { name: texts.stopping });
    await phase('writing');
    const dialog = await screen.findByRole('alertdialog', { name: texts.writing });
    expect(dialog.textContent).toContain('fecha sozinho quando a gravação terminar');
    expect(within(dialog).queryByRole('button')).toBeNull();
    await userEvent.setup().keyboard('{Escape}');
    expect(screen.getByRole('alertdialog', { name: texts.writing })).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
    await phase('done');
    await waitFor(() => {
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
  });

  it('gravação demorada: continuar esperando volta ao aviso; fechar mesmo assim chama quit_force', async () => {
    const { phase, backend } = await openWaiting({ quit_force: () => null });
    const user = userEvent.setup();
    await phase('overdue');
    let dialog = await screen.findByRole('alertdialog', { name: texts.overdue });
    await user.click(within(dialog).getByRole('button', { name: 'Continuar esperando' }));
    await screen.findByRole('alertdialog', { name: texts.writing });
    expect(backend.callsOf('quit_force')).toHaveLength(0);

    await phase('overdue');
    dialog = await screen.findByRole('alertdialog', { name: texts.overdue });
    await user.click(within(dialog).getByRole('button', { name: 'Fechar mesmo assim' }));
    await waitFor(() => {
      expect(backend.callsOf('quit_force')).toHaveLength(1);
    });
  });

  it('depois de confirmar com o jogo aberto, o aviso da gravação toma o lugar da pergunta', async () => {
    const { phase, backend, row } = await openWaiting({
      test_quit_app: () => deferred<null>().promise,
    });
    await act(async () => {
      await backend.emit('game-quit-requested', { game: makeGame(row.id, 'running') });
    });
    await userEvent
      .setup()
      .click(await screen.findByRole('button', { name: 'Fechar o jogo e o Warden' }));
    await phase('writing');
    await screen.findByRole('alertdialog', { name: texts.writing });
    await waitFor(() => {
      expect(screen.getAllByRole('alertdialog')).toHaveLength(1);
    });
  });

  it('com config não salva, a pergunta dela vem antes: segura o fechamento e não avisa', async () => {
    const held = vi.spyOn(closing, 'isCloseHeld').mockReturnValue(true);
    const { phase, backend } = await openWaiting({ quit_hold: () => null });
    await phase('writing');
    await waitFor(() => {
      expect(backend.callsOf('quit_hold')).toHaveLength(1);
    });
    expect(screen.queryByRole('alertdialog')).toBeNull();
    held.mockReturnValue(false);
    await phase('writing');
    await screen.findByRole('alertdialog', { name: texts.writing });
  });
});

describe('"Apagar mundos de teste…" com o mundo do teste com servidor', () => {
  async function openDeleteWorlds(handlers: Record<string, Handler>) {
    const { backend, url } = editorBackend({
      handlers: {
        pack_test_settings_get: () =>
          makeTestSettingsView({ instanceExists: true, hasWorlds: true }),
        ...handlers,
      },
    });
    await openPack(url);
    const user = userEvent.setup();
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    await user.click(await screen.findByRole('menuitem', { name: /Apagar mundos de teste/ }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Apagar mundos de teste?' });
    return { backend, dialog };
  }

  it('lista os dois mundos e diz qual é do servidor, mesmo com nomes iguais', async () => {
    const { dialog } = await openDeleteWorlds({
      instance_worlds_list: () => [makeTestWorld('world'), makeTestWorld('world', 'server')],
    });
    const items = await within(dialog).findAllByRole('listitem');
    expect(items.map((item) => item.textContent)).toEqual([
      'world',
      'world (do teste com servidor)',
    ]);
    expect(within(dialog).getByRole('button', { name: 'Apagar 2 mundos' })).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('se a lista não pôde ser lida, mostra o erro em vez de dizer que não há mundos', async () => {
    const { dialog } = await openDeleteWorlds({
      instance_worlds_list: () => ipcError(makeAppError()),
    });
    expect(await within(dialog).findByText('Detalhes técnicos')).toBeDefined();
    expect(dialog.textContent).not.toContain('A instância de teste não tem mundos.');
  });
});
