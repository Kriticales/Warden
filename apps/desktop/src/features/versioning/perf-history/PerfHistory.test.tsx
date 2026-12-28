/**
 * Desempenho entre versões (SPEC T33) no app inteiro, com o backend simulado: a página e os
 * seus estados, o bloco do Histórico e o aviso no resultado do teste. CA-T33-02 (o que ficou de
 * fora aparece com o motivo) e CA-T33-05 (tabela equivalente, selo com ícone e palavra, axe).
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type {
  PerfHistory,
  TestProfilesView,
  TestRequest,
  TestSessionSummary,
} from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { deferred, type Handler } from '../../../test/backend';
import { renderApp } from '../../../test/render';
import { editorBackend } from '../../pack-editor/testing';
import { profilesHandlers } from '../../test/profiles/profiles.fixtures';
import { makeSession, makeSessionView } from '../../test/test.fixtures';
import { makeHistory } from '../versioning.fixtures';
import {
  makeComparison,
  makeExclusions,
  makeHeavierHistory,
  makeMeasure,
  makePerfHistory,
  makePoint,
  makeTwoProfiles,
} from './perf.fixtures';

function setup(report: PerfHistory, handlers: Record<string, Handler> = {}) {
  return editorBackend({
    handlers: {
      perf_history: () => report,
      history_get: () => makeHistory(),
      test_profiles_get: () => makeTwoProfiles(),
      ...handlers,
    },
  });
}

async function openPage(report: PerfHistory, handlers: Record<string, Handler> = {}) {
  const env = setup(report, handlers);
  renderApp(`${env.url}/historico/desempenho`);
  await screen.findByRole(
    'heading',
    { level: 1, name: 'Desempenho entre versões' },
    { timeout: 10_000 },
  );
  await waitFor(() => {
    expect(screen.queryByText('Carregando os testes das versões salvas…')).toBeNull();
  });
  return env;
}

/** As células de uma linha da tabela, pela versão. */
function row(version: string): string[] {
  const table = screen.getByRole('table');
  const cell = within(table).getByRole('cell', { name: version });
  const line = cell.closest('tr');
  if (!line) throw new Error(`sem linha para ${version}`);
  return within(line)
    .getAllByRole('cell')
    .map((item) => item.textContent);
}

describe('Desempenho entre versões (T33)', () => {
  it('CA-T33-02 e 05: uma linha por versão com a mediana e a contagem, o que ficou de fora, a privacidade; axe', async () => {
    await openPage(
      makePerfHistory({
        excluded: makeExclusions({
          profiles: [{ id: 'fraco', name: 'PC fraco', tests: 2 }],
          firstLaunch: 1,
          crashed: 1,
          performance: 1,
        }),
      }),
    );
    expect(
      screen.getByRole('table', {
        name: 'Tempo para abrir por versão salva: mediana dos testes neste computador',
      }),
    ).toBeDefined();
    expect(row('1.3.0')).toEqual(['1.3.0', '28/09/2026', '1 min 31 s', '3', 'primeira com testes']);
    expect(row('1.4.0')[4]).toBe('+7 s (+7%)');
    expect(row('1.4.1')).toEqual(['1.4.1', '28/09/2026', '—', '0', 'sem testes comparáveis']);
    const back = document.querySelector<HTMLAnchorElement>('.back-link a');
    expect(back?.textContent).toBe('Histórico');
    expect(back?.getAttribute('href')).toMatch(/\/historico$/);

    await userEvent.setup().click(screen.getByText('5 testes ficaram de fora · Ver por quê'));
    const reasons = screen.getByText(/com o perfil PC fraco/).closest('ul');
    expect(
      within(reasons as HTMLElement)
        .getAllByRole('listitem')
        .map((i) => i.textContent),
    ).toEqual([
      '2 testes com o perfil PC fraco · outro perfil: a memória e os ajustes mudam o resultado',
      '1 teste foi a primeira abertura depois de recriar a instância de teste · a primeira abertura é sempre mais lenta',
      '1 teste travou antes de carregar',
      '1 teste com perfil de desempenho · o registro detalhado deixa o carregamento mais lento',
    ]);
    expect(
      screen.getByText(
        'Os números vêm só dos seus testes neste computador. Nada disso sai do seu computador.',
      ),
    ).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('versão mais pesada: aviso com os números, selo com palavra e linha marcada; axe', async () => {
    await openPage(makeHeavierHistory());
    expect(screen.getByText('A versão 1.5.0 está mais pesada')).toBeDefined();
    expect(
      screen.getByText(
        'Abre em 2 min 6 s, 21% mais lenta que a 1.4.2 (1 min 44 s), comparando 3 testes de cada versão com o perfil Padrão neste computador.',
      ),
    ).toBeDefined();
    expect(screen.getByRole('button', { name: 'Testar com perfil de desempenho' })).toBeDefined();
    expect(screen.getByText('Mais pesada')).toBeDefined();
    expect(row('1.5.0')[4]).toBe('+22 s (+21%) · mais pesada');
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('com quantidades diferentes de testes, o aviso não diz "de cada versão"', async () => {
    const report = makeHeavierHistory();
    report.versions[4] = makePoint('1.5.0', 126_000, 2, 104_000, {
      comparison: makeComparison(),
    });
    await openPage(report);
    expect(
      screen.getByText('Abre em 2 min 6 s, 21% mais lenta que a 1.4.2 (1 min 44 s).'),
    ).toBeDefined();
  });

  it('só uma versão com testes: pede outra, e as alterações não salvas com um teste vão junto', async () => {
    await openPage(
      makePerfHistory({
        versions: [makePoint('1.4.1', null, 0), makePoint('1.4.2', 104_000, 2)],
        now: makePoint(null, 101_000, 1),
      }),
    );
    expect(screen.getByText('Salve outra versão e teste para comparar.')).toBeDefined();
    expect(
      screen.getByText(
        'Por enquanto só a 1.4.2 tem testes comparáveis neste computador. Agora (não salvo) tem 1 teste: poucos testes para comparar. Teste de novo para confirmar.',
      ),
    ).toBeDefined();
    expect(screen.queryByText(/Agora \(não salvo\) abre em/)).toBeNull();
    expect(screen.getByText('Nenhum teste ficou de fora.')).toBeDefined();
  });

  it('menos de dois testes numa versão: poucos testes, sem aviso de mais pesada', async () => {
    const report = makePerfHistory();
    report.versions[3] = makePoint('1.4.2', 140_000, 1, 98_000, {
      comparison: makeComparison({ version: '1.4.0', few: true, heavier: null, percent: null }),
    });
    await openPage(report);
    expect(
      screen.getByText('Poucos testes para comparar. Teste de novo para confirmar.'),
    ).toBeDefined();
    expect(screen.queryByText(/está mais pesada/)).toBeNull();
  });

  it('alterações não salvas aparecem como "Agora (não salvo)", sem aviso de mais pesada', async () => {
    await openPage(makePerfHistory({ now: makePoint(null, 190_000, 2, 104_000) }));
    expect(screen.getByText('Agora (não salvo) abre em 3 min 10 s')).toBeDefined();
    expect(
      screen.getByText(
        'Testes de alterações não salvas não viram uma barra: entram no gráfico quando você salvar a versão.',
      ),
    ).toBeDefined();
    expect(screen.queryByText(/mais lenta/)).toBeNull();
    expect(within(screen.getByRole('table')).queryByText(/Agora/)).toBeNull();
  });

  it('medida e perfil: o tick só aparece com dados do spark; outro perfil é pedido ao Rust', async () => {
    const asked: unknown[] = [];
    const report = makePerfHistory();
    report.versions[3] = makePoint('1.4.2', 104_000, 3, 98_000, {
      tick: makeMeasure(33, 2),
    });
    await openPage(report, {
      perf_history: (args) => {
        asked.push(args.profile);
        return args.profile === 'fraco'
          ? makePerfHistory({
              profile: 'fraco',
              profileTested: false,
              versions: [makePoint('1.4.2', null, 0)],
              excluded: makeExclusions({ profiles: [{ id: 'default', name: '', tests: 10 }] }),
            })
          : report;
      },
    });
    const user = userEvent.setup();
    const show = screen.getByRole('radiogroup', { name: 'Mostrar' });
    await user.click(within(show).getByRole('radio', { name: 'Tempo por tick' }));
    expect(screen.getByRole('table', { name: /^Tempo por tick por versão salva/ })).toBeDefined();
    expect(row('1.4.2')[2]).toBe('33 ms');

    await user.selectOptions(screen.getByLabelText('Perfil do teste'), 'fraco');
    expect(
      await screen.findByRole('heading', {
        name: 'Nenhum teste com o perfil PC fraco neste computador.',
      }),
    ).toBeDefined();
    expect(asked).toContain('fraco');
    await user.click(screen.getByRole('button', { name: 'Voltar para o perfil Padrão' }));
    expect(await screen.findByRole('table')).toBeDefined();
  });

  it('sem testes comparáveis: explica e oferece Testar, sem seletores; axe', async () => {
    await openPage(
      makePerfHistory({ profileTested: false, versions: [makePoint('1.4.2', null, 0)] }),
    );
    expect(screen.getByRole('heading', { name: 'Ainda não há testes comparáveis' })).toBeDefined();
    expect(screen.getByText('Cada teste normal deste pack entra aqui.')).toBeDefined();
    expect(screen.queryByRole('table')).toBeNull();
    expect(screen.queryByLabelText('Perfil do teste')).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();
  });
});

describe('"Testar" usa o perfil da tela, não o ativo (T33)', () => {
  const START = { test_start: () => deferred<TestSessionSummary>().promise };
  const chosen = { profile: 'fraco', replaceInstanceChanges: false };

  /** A página com o "PC fraco" escolhido (o ativo é o Padrão). */
  async function choose(weak: PerfHistory) {
    const env = await openPage(makePerfHistory(), {
      ...START,
      perf_history: (args) => (args.profile === 'fraco' ? weak : makePerfHistory()),
    });
    await userEvent.setup().selectOptions(screen.getByLabelText('Perfil do teste'), 'fraco');
    return env;
  }

  it('"Testar", com poucos testes', async () => {
    const weak = makePerfHistory({ profile: 'fraco', profileName: 'PC fraco' });
    weak.versions[3] = makePoint('1.4.2', 140_000, 1, 98_000, {
      comparison: makeComparison({ version: '1.4.0', few: true, heavier: null, percent: null }),
    });
    const { backend } = await choose(weak);
    await screen.findByText('Poucos testes para comparar. Teste de novo para confirmar.');
    // O "Testar" da página, não o do cabeçalho do pack.
    const page = within(screen.getByRole('main'));
    await userEvent.setup().click(page.getByRole('button', { name: 'Testar' }));
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      ...chosen,
      mode: 'normal',
    } satisfies TestRequest);
  });

  it('"Testar com perfil de desempenho", na versão mais pesada', async () => {
    const { backend } = await choose(makeHeavierHistory({ profile: 'fraco' }));
    await userEvent
      .setup()
      .click(await screen.findByRole('button', { name: 'Testar com perfil de desempenho' }));
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      ...chosen,
      mode: 'performance',
    } satisfies TestRequest);
  });

  it('sem testes comparáveis, com o perfil escolhido', async () => {
    const weak = makePerfHistory({
      profile: 'fraco',
      versions: [makePoint('1.4.2', null, 0)],
    });
    const { backend } = await choose(weak);
    await screen.findByRole('heading', { name: 'Ainda não há testes comparáveis' });
    // O "Testar" da página, não o do cabeçalho do pack.
    const page = within(screen.getByRole('main'));
    await userEvent.setup().click(page.getByRole('button', { name: 'Testar' }));
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      ...chosen,
      mode: 'normal',
    } satisfies TestRequest);
  });
});

describe('O perfil da página acompanha os perfis do pack (T11 e T33)', () => {
  /** `perf_history` como o Rust: sem perfil pedido, vale o em uso; cada perfil com o seu tempo. */
  function perProfile(view: TestProfilesView): Handler {
    return (args) => {
      const id = (args.profile as string | null) ?? view.active;
      const report = makePerfHistory({ profile: id });
      report.versions[3] = makePoint('1.4.2', id === 'fraco' ? 200_000 : 100_000, 1, 98_000, {
        comparison: makeComparison({ version: '1.4.0', few: true, heavier: null, percent: null }),
      });
      return report;
    };
  }

  async function open(path: 'historico' | 'historico/desempenho') {
    const profiles = profilesHandlers(makeTwoProfiles());
    const env = setup(makePerfHistory(), {
      ...profiles.handlers,
      perf_history: perProfile(profiles.view),
      test_start: () => deferred<TestSessionSummary>().promise,
    });
    renderApp(`${env.url}/${path}`);
    return { ...env, user: userEvent.setup() };
  }

  const header = () => screen.getByRole('banner', { name: 'Pack aberto' });
  const picker = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Perfil do teste' });

  async function menu(user: ReturnType<typeof userEvent.setup>) {
    await user.click(within(header()).getByRole('button', { name: 'Mais opções do teste' }));
    return within(await screen.findByRole('menu'));
  }

  async function expectLoadTime(text: string) {
    await waitFor(() => {
      expect(row('1.4.2')[2]).toBe(text);
    });
  }

  it('trocar o perfil em uso no menu ▾ relê os números do seletor', async () => {
    const { user } = await open('historico/desempenho');
    await screen.findByRole('table', {}, { timeout: 10_000 });
    await expectLoadTime('1 min 40 s');

    const items = await menu(user);
    await user.click(await items.findByRole('menuitemradio', { name: /PC fraco/ }));

    await expectLoadTime('3 min 20 s');
    expect(picker().value).toBe('fraco');
  });

  it('apagar o perfil escolhido na página volta ao em uso, nos números e no "Testar"', async () => {
    const { backend, user } = await open('historico/desempenho');
    await screen.findByRole('table', {}, { timeout: 10_000 });
    await user.selectOptions(picker(), 'fraco');
    await expectLoadTime('3 min 20 s');

    const items = await menu(user);
    await user.click(
      await items.findByRole('menuitem', { name: /Ajustes do teste neste computador/ }),
    );
    await screen.findByRole('combobox', { name: 'Perfil do teste' });
    const dialog = within(screen.getByRole('dialog'));
    await user.selectOptions(dialog.getByRole('combobox', { name: 'Perfil do teste' }), 'fraco');
    await user.click(dialog.getByRole('button', { name: 'Apagar' }));
    const confirm = within(await screen.findByRole('alertdialog'));
    await user.click(confirm.getByRole('button', { name: 'Apagar perfil' }));
    await waitFor(() => {
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
    await user.click(dialog.getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });

    expect(picker().value).toBe('default');
    await expectLoadTime('1 min 40 s');
    const page = within(screen.getByRole('main'));
    await user.click(page.getByRole('button', { name: 'Testar' }));
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      mode: 'normal',
      profile: 'default',
      replaceInstanceChanges: false,
    } satisfies TestRequest);
  });

  it('o bloco do Histórico também relê quando o perfil em uso muda', async () => {
    const { user } = await open('historico');
    const block = await screen.findByRole(
      'region',
      { name: 'Desempenho entre versões' },
      { timeout: 10_000 },
    );
    expect(within(block).getByText('1.4.2 abre em 1 min 40 s')).toBeDefined();

    const items = await menu(user);
    await user.click(await items.findByRole('menuitemradio', { name: /PC fraco/ }));

    expect(await screen.findByText('1.4.2 abre em 3 min 20 s')).toBeDefined();
  });
});

describe('Bloco do Histórico (T17 e T33)', () => {
  async function openHistory(report: PerfHistory) {
    const env = setup(report);
    renderApp(`${env.url}/historico`);
    await screen.findByRole('heading', { level: 2, name: 'Versões' }, { timeout: 10_000 });
    return env;
  }

  it('resume a versão mais nova com testes e leva à página', async () => {
    await openHistory(makeHeavierHistory());
    const block = await screen.findByRole('region', { name: 'Desempenho entre versões' });
    expect(
      within(block).getByText('1.5.0 abre em 2 min 6 s, 21% mais lenta que a 1.4.2'),
    ).toBeDefined();
    expect(
      within(block)
        .getByRole('link', { name: 'Ver desempenho entre versões' })
        .getAttribute('href'),
    ).toMatch(/\/historico\/desempenho$/);
  });

  it('sem teste comparável, o bloco não aparece', async () => {
    await openHistory(makePerfHistory({ versions: [], now: makePoint(null, 100_000, 2) }));
    expect(screen.queryByRole('region', { name: 'Desempenho entre versões' })).toBeNull();
  });
});

describe('Aviso no resultado do teste (T13 e T33)', () => {
  async function openResult(report: PerfHistory, handlers: Record<string, Handler> = {}) {
    const session = makeSession({
      perf: {
        peakRssMb: 5000,
        loadedMs: 126_000,
        worldMs: null,
        previous: null,
        heap: null,
        findings: [],
      },
    });
    const env = setup(report, {
      test_sessions_list: () => [session],
      test_session_get: () => makeSessionView(session),
      ...handlers,
    });
    renderApp(`${env.url}/teste`);
    await screen.findByRole('heading', { level: 1, name: /O jogo fechou/ }, { timeout: 10_000 });
    return env;
  }

  it('"Esta versão está mais pesada", com os números e os dois botões', async () => {
    await openResult(makeHeavierHistory());
    expect(await screen.findByText('Esta versão está mais pesada')).toBeDefined();
    expect(screen.getByText(/^Abre em 2 min 6 s, 21% mais lenta que a 1\.4\.2/)).toBeDefined();
    expect(screen.getByRole('link', { name: 'Ver desempenho entre versões' })).toBeDefined();
    expect(screen.getByRole('button', { name: 'Testar com perfil de desempenho' })).toBeDefined();
  });

  it('o teste com perfil de desempenho usa o perfil daquele resultado', async () => {
    const { backend } = await openResult(makeHeavierHistory({ profile: 'fraco' }), {
      test_start: () => deferred<TestSessionSummary>().promise,
    });
    await userEvent
      .setup()
      .click(await screen.findByRole('button', { name: 'Testar com perfil de desempenho' }));
    expect(backend.callsOf('test_start')[0]?.args.request).toEqual({
      mode: 'performance',
      profile: 'fraco',
      replaceInstanceChanges: false,
    } satisfies TestRequest);
  });

  it('sem o teste numa versão mais pesada, não aparece', async () => {
    await openResult(makePerfHistory());
    expect(screen.queryByText('Esta versão está mais pesada')).toBeNull();
  });
});
