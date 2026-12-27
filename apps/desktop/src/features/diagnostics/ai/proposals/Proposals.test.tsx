/**
 * Propostas do Sculk e consultas externas na conversa (SPEC T14 passos 2 e 3; ROADMAP D-14), com
 * o backend simulado: os cartões com Aplicar e Descartar (nada é chamado antes do clique), o
 * diálogo com a diferença exata e o token do que foi mostrado (CA-T14-12), os dados do pack
 * relidos depois de Aplicar (lista de Mods, linha do pack, Meus packs), Descartar sem gravar, o
 * pack mudado no meio, a espera enquanto o Sculk responde, os estados aplicada e descartada, o
 * bloco "Enviado ao GitHub" byte a byte (CA-T14-03) e o selo "Esperando você" na lista de
 * conversas quando há proposta para decidir.
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type {
  AiConversationView,
  Inventory,
  Proposal,
  ProposalApplied,
  ProposalReview,
  Recovery,
  ToolStep,
} from '../../../../lib/ipc/bindings';
import { axePage } from '../../../../test/axe';
import { deferred, ipcError, type Handler } from '../../../../test/backend';
import { makeAppError } from '../../../../test/factories';
import { renderApp } from '../../../../test/render';
import { makeNode, makePlan as makeAddPlan } from '../../../add/add.fixtures';
import { makePlan } from '../../../bisect/bisect.fixtures';
import { makeInventory } from '../../../pack-editor/editor.fixtures';
import { editorBackend } from '../../../pack-editor/testing';
import { fakeAiHandlers } from '../../../settings/ai/testing';
import { CONVERSATION_ID, makeSummary, makeTurn, makeView } from '../ai.fixtures';

const BEFORE = '[trains]\nmaxAssemblyLength = 128\n';
const AFTER = '[trains]\nmaxAssemblyLength = 256\n';

function makeProposal(overrides: Partial<Proposal> = {}): Proposal {
  return {
    id: 'p1',
    turn: 0,
    change: {
      kind: 'editConfig',
      path: 'config/create-common.toml',
      key: ['trains', 'maxAssemblyLength'],
      value: '256',
    },
    reason: 'Trens longos passam do limite e travam o servidor.',
    evidence: [
      {
        id: 'config:config/create-common.toml#L2',
        quote: 'maxAssemblyLength = 128',
        status: 'valid',
        sourceText: 'maxAssemblyLength = 128',
      },
    ],
    summary: {
      target: 'config/create-common.toml: trains.maxAssemblyLength',
      from: '128',
      to: '256',
    },
    state: { state: 'pending' },
    createdAtMs: Date.UTC(2026, 9, 3, 21, 19),
    ...overrides,
  };
}

const BISECT: Proposal = makeProposal({
  id: 'p2',
  change: { kind: 'startBisect' },
  reason: 'As evidências não bastam para apontar um mod.',
  summary: { target: null, from: null, to: null },
});

function makeReview(): ProposalReview {
  return {
    proposalId: 'p1',
    token: 'token-da-previa',
    changesPack: true,
    preview: {
      kind: 'editConfig',
      path: 'config/create-common.toml',
      key: 'trains.maxAssemblyLength',
      before: BEFORE,
      after: AFTER,
    },
  };
}

const GITHUB_STEP: ToolStep = {
  callId: 'call_9',
  name: 'search_mod_issues',
  args: '{"mod_id":"railways","query":"NoSuchMethodError tickBogeys"}',
  sent: '{"functionResponse":{"id":"call_9","name":"search_mod_issues","response":{"itens":[{"id":"issue:Layers-of-Railways/Railway#412","texto":"#412 (fechada) NoSuchMethodError tickBogeys"}]}}}',
  ok: true,
  denied: false,
  external: {
    service: 'github',
    request:
      'GET https://api.github.com/search/issues?q=repo%3ALayers-of-Railways%2FRailway+is%3Aissue+NoSuchMethodError+tickBogeys&per_page=5',
    repository: 'Layers-of-Railways/Railway',
    terms: 'NoSuchMethodError tickBogeys',
    cached: false,
  },
};

function setup(proposals: Proposal[], handlers: Record<string, Handler> = {}) {
  const secrets = {
    curseforge: false,
    gemini: true,
    openai: false,
    anthropic: false,
    github: false,
  } as const;
  return editorBackend({
    handlers: {
      ...fakeAiHandlers(() => secrets).handlers,
      secrets_status: () => secrets,
      ai_conversations_list: () => [makeSummary({ pendingProposals: 1 })],
      ai_conversation_get: () =>
        makeView({ proposals, turns: [makeTurn({ steps: [GITHUB_STEP] })] }),
      ai_proposal_review: () => makeReview(),
      ai_proposal_apply: () => ({
        proposal: makeProposal({
          state: {
            state: 'applied',
            atMs: Date.now(),
            safetyPoint: '20261003T211900Z-proposta-da-ia',
          },
        }),
        safetyPoint: '20261003T211900Z-proposta-da-ia',
      }),
      ai_proposal_discard: () => makeProposal({ state: { state: 'discarded', atMs: Date.now() } }),
      ...handlers,
    },
  });
}

const APPLIED: Proposal = makeProposal({
  state: { state: 'applied', atMs: Date.UTC(2026, 9, 3, 21, 20), safetyPoint: 'ponto' },
});
const DISCARDED: Proposal = makeProposal({
  state: { state: 'discarded', atMs: Date.UTC(2026, 9, 3, 21, 20) },
});

/** O backend de verdade: a conversa relida depois da decisão traz a proposta já decidida. */
function decidable(handlers: Record<string, Handler> = {}) {
  let proposal = makeProposal();
  return setup([proposal], {
    ai_conversation_get: () => makeView({ proposals: [proposal] }),
    ai_proposal_apply: () => {
      proposal = APPLIED;
      return { proposal, safetyPoint: 'ponto' };
    },
    ai_proposal_discard: () => {
      proposal = DISCARDED;
      return proposal;
    },
    ...handlers,
  });
}

/** Abre o diálogo de Aplicar da proposta, com a diferença já na tela. */
async function openApply(user: ReturnType<typeof userEvent.setup>, card: HTMLElement) {
  await user.click(within(card).getByRole('button', { name: /^Aplicar a proposta/ }));
  const dialog = await screen.findByRole('dialog', { name: 'Aplicar a proposta?' });
  await within(dialog).findByText('config/create-common.toml');
  return dialog;
}

async function openConversation(url: string) {
  renderApp(`${url}/ia/${CONVERSATION_ID}`);
  await screen.findByRole(
    'heading',
    { level: 2, name: makeSummary().title ?? '' },
    { timeout: 10_000 },
  );
  return screen.findByRole('region', {
    name: 'Mudar config/create-common.toml: trains.maxAssemblyLength de 128 para 256',
  });
}

describe('Propostas do Sculk (D-14)', () => {
  it('CA-T14-12: nada muda até Aplicar; Aplicar mostra a diferença e grava o que foi mostrado; o pack é relido; axe', async () => {
    const { backend, url } = decidable();
    const card = await openConversation(url);
    expect(
      within(card).getByText('Trens longos passam do limite e travam o servidor.'),
    ).toBeDefined();
    expect(within(card).getByText('Com base em')).toBeDefined();
    expect(within(card).getByText(/config\/create-common\.toml, linha 2/)).toBeDefined();
    expect(screen.getByText('Nada muda no pack sem você clicar em Aplicar.')).toBeDefined();
    expect(backend.callsOf('ai_proposal_review')).toHaveLength(0);
    expect(backend.callsOf('ai_proposal_apply')).toHaveLength(0);

    const user = userEvent.setup();
    const apply = within(card).getByRole('button', { name: /^Aplicar a proposta/ });
    await user.click(apply);
    const dialog = await screen.findByRole('dialog', { name: 'Aplicar a proposta?' });
    expect(within(dialog).getByText(/cria um ponto de segurança/)).toBeDefined();
    await within(dialog).findByText('config/create-common.toml');
    expect(within(dialog).getByText(/maxAssemblyLength = 256/)).toBeDefined();
    expect(within(dialog).getByText(/maxAssemblyLength = 128/)).toBeDefined();
    expect(backend.callsOf('ai_proposal_apply')).toHaveLength(0);
    expect(await axePage(document.body)).toHaveNoViolations();

    const reads = (command: string) => backend.callsOf(command).length;
    const before = ['pack_get', 'inventory_list', 'ai_conversation_get'].map(reads);
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(backend.callsOf('ai_proposal_apply')[0]?.args).toEqual({
      packId: expect.any(String) as string,
      conversationId: CONVERSATION_ID,
      proposalId: 'p1',
      token: 'token-da-previa',
    });
    // Dados sempre atuais: a linha do pack (cabeçalho), a lista de Mods e a conversa são
    // relidas (Meus packs também é invalidada; aqui não está na tela).
    await waitFor(() => {
      const after = ['pack_get', 'inventory_list', 'ai_conversation_get'].map(reads);
      after.forEach((count, index) => {
        expect(count).toBeGreaterThan(before[index] ?? 0);
      });
    });
    // O botão que abriu sumiu com a decisão: o foco vai para o título do cartão.
    await waitFor(() => {
      expect(document.activeElement).toBe(within(card).getByRole('heading', { level: 3 }));
    });
    expect(backend.callsOf('ai_proposal_discard')).toHaveLength(0);
  });

  it.each([
    ['alpha', 'É uma versão alfa: ainda está em teste e pode ter defeitos.'],
    ['beta', 'É uma versão beta: ainda está em teste e pode ter defeitos.'],
    ['release', null],
  ] as const)(
    'a troca para uma versão %s mostra o canal só se não é estável',
    async (channel, notice) => {
      const proposal = makeProposal({
        change: { kind: 'changeVersion', path: 'mods/create.pw.toml', version: '2.9.0' },
        summary: { target: 'Create', from: '2.8.17', to: '2.9.0' },
      });
      const { url } = setup([proposal], {
        ai_proposal_review: () => ({
          ...makeReview(),
          preview: {
            kind: 'changeVersion',
            plan: {
              path: 'mods/create.pw.toml',
              name: 'Create',
              current: '2.8.17',
              to: {
                id: 'V290',
                number: '2.9.0',
                channel,
                published: '2026-03-01T00:00:00Z',
                fileName: 'create-2.9.0.jar',
                installed: false,
                older: false,
              },
              same: false,
              downgrade: false,
              newDependencies: [],
              conflicts: [],
            },
          },
        }),
      });
      renderApp(`${url}/ia/${CONVERSATION_ID}`);
      const user = userEvent.setup();
      await user.click(
        await screen.findByRole('button', { name: /^Aplicar a proposta/ }, { timeout: 10_000 }),
      );
      const preview = await screen.findByTestId('previa-versao');
      expect(within(preview).getByText('Create: 2.8.17 → 2.9.0')).toBeDefined();
      if (notice) expect(within(preview).getByText(notice)).toBeDefined();
      else expect(within(preview).queryByText(/ainda está em teste/)).toBeNull();
    },
  );

  it('enquanto aplica, Esc, X e Cancelar não fecham o diálogo; se a gravação falha, o erro aparece nele', async () => {
    const applying = deferred<never>();
    const { url } = decidable({ ai_proposal_apply: () => applying.promise });
    const card = await openConversation(url);
    const user = userEvent.setup();
    const dialog = await openApply(user, card);
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    await within(dialog).findByRole('button', { name: 'Aplicando…' });

    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog', { name: 'Aplicar a proposta?' })).toBe(dialog);
    await user.click(within(dialog).getByRole('button', { name: 'Fechar' }));
    expect(screen.queryByRole('dialog', { name: 'Aplicar a proposta?' })).toBe(dialog);
    const cancel = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Cancelar' });
    expect(cancel.disabled).toBe(true);

    applying.fail(makeAppError({ domain: 'ai', code: 'PROPOSAL_STALE' }));
    expect(
      await within(dialog).findByText(/O pack mudou desde que a diferença foi mostrada/),
    ).toBeDefined();
    // Terminou: dá para sair de novo.
    await waitFor(() => {
      expect(cancel.disabled).toBe(false);
    });
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it('depois de aplicar, a diferença da proposta já aplicada não é pedida de novo', async () => {
    const applying = deferred<ProposalApplied>();
    const reread = deferred<AiConversationView>();
    let applied = false;
    const { backend, url } = decidable({
      ai_conversation_get: () =>
        applied ? reread.promise : makeView({ proposals: [makeProposal()] }),
      ai_proposal_review: () =>
        applied ? ipcError(makeAppError({ domain: 'ai', code: 'PROPOSAL_STALE' })) : makeReview(),
      ai_proposal_apply: () => applying.promise,
    });
    const card = await openConversation(url);
    const user = userEvent.setup();
    const dialog = await openApply(user, card);
    const reads = backend.callsOf('ai_conversation_get').length;
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    await within(dialog).findByRole('button', { name: 'Aplicando…' });
    applied = true;
    applying.resolve({ proposal: APPLIED, safetyPoint: 'ponto' });
    // O pack está sendo relido e o diálogo continua aberto, com a diferença que foi aplicada.
    await waitFor(() => {
      expect(backend.callsOf('ai_conversation_get').length).toBeGreaterThan(reads);
    });
    expect(within(dialog).getByText(/maxAssemblyLength = 256/)).toBeDefined();
    expect(backend.callsOf('ai_proposal_review')).toHaveLength(1);
    reread.resolve(makeView({ proposals: [APPLIED] }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(backend.callsOf('ai_proposal_review')).toHaveLength(1);
  });

  it('com a lista de Mods demorando, o aviso de aplicada aparece e o foco fica no título do cartão', async () => {
    const inventory = deferred<Inventory>();
    let slow = false;
    const { url } = decidable({
      inventory_list: () => (slow ? inventory.promise : makeInventory()),
    });
    const card = await openConversation(url);
    const user = userEvent.setup();
    const dialog = await openApply(user, card);
    slow = true;
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    await within(card).findByText(/^Aplicada/);
    expect(await screen.findAllByText('Proposta aplicada.')).not.toHaveLength(0);
    await waitFor(() => {
      expect(document.activeElement).toBe(within(card).getByRole('heading', { level: 3 }));
    });
    inventory.resolve(makeInventory());
  });

  it('com a lista de conversas demorando, o aviso de descartada aparece e o foco fica no título do cartão', async () => {
    const list = deferred<never[]>();
    let slow = false;
    const { url } = decidable({
      ai_conversations_list: () => (slow ? list.promise : [makeSummary({ pendingProposals: 1 })]),
    });
    const card = await openConversation(url);
    const user = userEvent.setup();
    slow = true;
    await user.click(within(card).getByRole('button', { name: /^Descartar a proposta/ }));
    await within(card).findByText('Descartada');
    expect(await screen.findAllByText('Proposta descartada.')).not.toHaveLength(0);
    await waitFor(() => {
      expect(document.activeElement).toBe(within(card).getByRole('heading', { level: 3 }));
    });
    list.resolve([]);
  });

  it('a proposta decidida por um evento, sem ação aqui, não puxa o foco', async () => {
    let proposal = makeProposal();
    const { backend, row, url } = setup([proposal], {
      ai_conversation_get: () => makeView({ proposals: [proposal] }),
    });
    const card = await openConversation(url);
    const focused = document.activeElement;
    proposal = APPLIED;
    await backend.emit('ai-conversation-updated', {
      packId: row.id,
      conversationId: CONVERSATION_ID,
    });
    await within(card).findByText(/^Aplicada/);
    expect(document.activeElement).toBe(focused);
    expect(screen.queryByText('Proposta aplicada.')).toBeNull();
  });

  it('Descartar não abre a diferença nem aplica', async () => {
    const { backend, url } = setup([makeProposal()]);
    const card = await openConversation(url);
    await userEvent
      .setup()
      .click(within(card).getByRole('button', { name: /^Descartar a proposta/ }));
    await waitFor(() => {
      expect(backend.callsOf('ai_proposal_discard')).toHaveLength(1);
    });
    expect(backend.callsOf('ai_proposal_discard')[0]?.args).toMatchObject({ proposalId: 'p1' });
    expect(backend.callsOf('ai_proposal_review')).toHaveLength(0);
    expect(backend.callsOf('ai_proposal_apply')).toHaveLength(0);
  });

  it('o pack mudou depois da diferença: o erro diz para revisar, a diferença é relida e o próximo Aplicar grava a nova', async () => {
    let reviews = 0;
    let applies = 0;
    const { backend, url } = setup([makeProposal()], {
      ai_proposal_review: () => {
        reviews += 1;
        return { ...makeReview(), token: reviews === 1 ? 'token-da-previa' : 'token-relido' };
      },
      ai_proposal_apply: () => {
        applies += 1;
        if (applies === 1) {
          return ipcError(makeAppError({ domain: 'ai', code: 'PROPOSAL_STALE' }));
        }
        return {
          proposal: makeProposal({
            state: { state: 'applied', atMs: Date.now(), safetyPoint: null },
          }),
          safetyPoint: null,
        };
      },
    });
    const card = await openConversation(url);
    const user = userEvent.setup();
    await user.click(within(card).getByRole('button', { name: /^Aplicar a proposta/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Aplicar a proposta?' });
    await within(dialog).findByText('config/create-common.toml');
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    expect(
      await within(dialog).findByText(
        /O pack mudou desde que a diferença foi mostrada\. Nada foi gravado/,
      ),
    ).toBeDefined();
    await waitFor(() => {
      expect(backend.callsOf('ai_proposal_review').length).toBeGreaterThanOrEqual(2);
    });
    await waitFor(() => {
      expect(within(dialog).getByRole('button', { name: 'Aplicar' })).toHaveProperty(
        'disabled',
        false,
      );
    });
    await user.click(within(dialog).getByRole('button', { name: 'Aplicar' }));
    await waitFor(() => {
      expect(backend.callsOf('ai_proposal_apply')).toHaveLength(2);
    });
    expect(backend.callsOf('ai_proposal_apply')[1]?.args).toMatchObject({
      token: 'token-relido',
    });
  });

  it('enquanto o Sculk responde nesta conversa, os botões esperam', async () => {
    const { url } = setup([makeProposal()], {
      ai_conversation_get: () =>
        makeView({ proposals: [makeProposal()], live: { kind: 'thinking' } }),
    });
    const card = await openConversation(url);
    expect(
      within(card).getByRole<HTMLButtonElement>('button', { name: /^Aplicar a proposta/ }).disabled,
    ).toBe(true);
    expect(
      within(card).getByText('Espere o Sculk terminar de responder para decidir.'),
    ).toBeDefined();
  });

  it('aplicada e descartada mostram o estado, sem os botões de decisão', async () => {
    const applied = makeProposal({
      state: { state: 'applied', atMs: Date.now(), safetyPoint: 'ponto' },
    });
    const discarded = makeProposal({
      id: 'p3',
      change: { kind: 'removeMod', path: 'mods/railways.pw.toml' },
      summary: { target: 'Steam n Rails', from: null, to: null },
      state: { state: 'discarded', atMs: Date.now() },
    });
    const { url } = setup([applied, discarded]);
    const card = await openConversation(url);
    expect(within(card).getByText(/Aplicada hoje, .* · ponto de segurança criado/)).toBeDefined();
    expect(within(card).queryByRole('button', { name: /^Aplicar a proposta/ })).toBeNull();
    expect(within(card).getByRole('button', { name: 'Testar agora' })).toBeDefined();
    expect(within(card).getByRole('button', { name: /^Desfazer/ })).toBeDefined();
    const removed = screen.getByRole('region', { name: 'Remover Steam n Rails' });
    expect(within(removed).getByText('Descartada')).toBeDefined();
    expect(within(removed).getByText('Nada foi gravado no pack.')).toBeDefined();
  });

  it('a busca do culpado proposta abre o diálogo normal; a proposta fica aceita ao começar', async () => {
    const { backend, url } = setup([makeProposal(), BISECT], {
      bisect_plan: () => makePlan(),
      bisect_start: () => new Promise(() => undefined),
      ai_proposal_review: () => ({
        ...makeReview(),
        proposalId: 'p2',
        token: 'token-busca',
        changesPack: false,
        preview: { kind: 'startBisect' },
      }),
    });
    await openConversation(url);
    const card = screen.getByRole('region', { name: 'Encontrar o mod culpado' });
    expect(within(card).getByText(/testa o pack em rodadas/)).toBeDefined();
    const user = userEvent.setup();
    await user.click(
      within(card).getByRole('button', { name: /^Aplicar a proposta: Encontrar o mod culpado/ }),
    );
    const dialog = await screen.findByRole('dialog');
    // Abrir o diálogo não aceita nada; começar a busca aceita.
    expect(backend.callsOf('ai_proposal_apply')).toHaveLength(0);
    await user.click(await within(dialog).findByRole('button', { name: 'Começar a busca' }));
    await waitFor(() => {
      expect(backend.callsOf('ai_proposal_apply')[0]?.args).toMatchObject({
        proposalId: 'p2',
        token: 'token-busca',
      });
    });
    expect(backend.callsOf('bisect_start')).toHaveLength(1);
  });

  it('CA-T14-03: o bloco "Enviado ao GitHub" mostra byte a byte o pedido', async () => {
    const { url } = setup([makeProposal()]);
    await openConversation(url);
    const block = screen.getByTestId('enviado-github');
    expect(
      within(block).getByText(
        /^Enviado ao GitHub: busca de issues em Layers-of-Railways\/Railway com “NoSuchMethodError tickBogeys”/,
      ),
    ).toBeDefined();
    expect(within(block).getByLabelText('Pedido enviado ao GitHub').textContent).toBe(
      GITHUB_STEP.external?.request,
    );
    // O bloco da consulta para o Sculk continua logo abaixo, com o título da D-14.
    expect(
      screen.getByText(/busca de issues de railways com “NoSuchMethodError tickBogeys”/, {
        selector: '.tc__title',
      }).parentElement?.textContent,
    ).toContain('Enviado ao Sculk: busca de issues de railways');
  });

  it('a lista de conversas mostra o selo "Esperando você" enquanto há proposta para decidir', async () => {
    const { url } = setup([makeProposal()]);
    renderApp(`${url}/ia`);
    const aside = await screen.findByRole(
      'complementary',
      { name: 'Conversas' },
      { timeout: 10_000 },
    );
    const row = await within(aside).findByRole('link', { name: /^O mixin do Rails/ });
    expect(within(row).getByText('Esperando você')).toBeDefined();
    expect(within(row).queryByText('Respondida')).toBeNull();
  });

  it('o título das propostas da resposta conta quantas são', async () => {
    const { url } = setup([makeProposal(), BISECT]);
    await openConversation(url);
    expect(screen.getByText('2 propostas')).toBeDefined();
  });

  /** Abre Aplicar numa proposta com a diferença dada e devolve o corpo dela. */
  async function openPreview(preview: ProposalReview['preview'], testId: string) {
    const { url } = setup([makeProposal()], {
      ai_proposal_review: () => ({ ...makeReview(), preview }),
    });
    renderApp(`${url}/ia/${CONVERSATION_ID}`);
    const user = userEvent.setup();
    await user.click(
      await screen.findByRole('button', { name: /^Aplicar a proposta/ }, { timeout: 10_000 }),
    );
    return screen.findByTestId(testId);
  }

  it('adicionar beta ou alfa avisa no item, também nas dependências; a estável, não', async () => {
    const plan = makeAddPlan({
      nodes: [
        makeNode({ channel: 'alpha' }),
        makeNode({
          projectId: 'P7dR8mSH',
          title: 'Fabric API',
          role: 'required',
          channel: 'beta',
          requiredBy: ['modrinth:mOgUt4GM'],
        }),
        makeNode({ projectId: 'EsAfCjCV', title: 'AppleSkin' }),
      ],
    });
    const preview = await openPreview({ kind: 'addMod', plan }, 'previa-adicionar');
    const [alpha, beta, release] = within(preview).getAllByRole('listitem');
    expect(alpha?.textContent).toContain(
      'É uma versão alfa: ainda está em teste e pode ter defeitos.',
    );
    expect(beta?.textContent).toContain(
      'É uma versão beta: ainda está em teste e pode ter defeitos.',
    );
    expect(release?.textContent).not.toContain('ainda está em teste');
  });

  function removal(way: Recovery, names: string[]): ProposalReview['preview'] {
    const targets = names.map((name) => ({
      key: name,
      path: `mods/${name}.jar`,
      name,
      files: [`mods/${name}.jar`],
    }));
    return {
      kind: 'removeMod',
      plan: {
        targets,
        dependents: [],
        orphans: [],
        recovery: targets.map((target) => ({ path: target.path, way })),
      },
    };
  }

  it('remover um arquivo que nenhuma versão salva guarda avisa que ele vai para a Lixeira', async () => {
    const preview = await openPreview(removal('trash', ['meu-mod']), 'previa-remover');
    expect(preview.textContent).toContain('ele vai para a Lixeira do sistema');
  });

  it('com mais de um arquivo para a Lixeira, diz quantos', async () => {
    const preview = await openPreview(removal('trash', ['um', 'dois']), 'previa-remover');
    expect(preview.textContent).toContain('2 arquivos que nenhuma versão salva guarda');
  });

  it('remover o que o Histórico guarda não fala em Lixeira', async () => {
    const preview = await openPreview(removal('history', ['meu-mod']), 'previa-remover');
    expect(preview.textContent).not.toContain('Lixeira');
  });
});
