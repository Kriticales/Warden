/**
 * Página "Itens repetidos entre mods" (SPEC T32; CA-T32-03 e CA-T32-05), nos estados do
 * protótipo aprovado.
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type { DuplicatesView, OperationSnapshot } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { deferred, ipcError, type Handler } from '../../../test/backend';
import { makeAppError, makeOperation } from '../../../test/factories';
import { renderApp } from '../../../test/render';
import { editorBackend } from '../../pack-editor/testing';
import { makeReport, WRONG_SIDE } from '../diagnostics.fixtures';
import {
  ALMOST_UNIFIED,
  makeDuplicates,
  makeLegacyDuplicates,
  makeMaterial,
  makeMaterialMod,
  makeTin,
} from './duplicates.fixtures';

/** Primeira tela do arquivo: roteador e consultas, numa máquina ocupada. */
const FIRST_PAINT = { timeout: 10_000 };

function open(view: DuplicatesView | null, handlers: Record<string, Handler> = {}) {
  const { backend, row, url } = editorBackend({
    handlers: { duplicates_get: () => view, ...handlers },
  });
  const app = renderApp(`${url}/problemas/repetidos`);
  return { ...backend, ...app, packId: row.id, user: userEvent.setup() };
}

function heading(name: string) {
  return screen.findByRole('heading', { level: 1, name }, FIRST_PAINT);
}

/** O cartão de um material. */
function card(name: string) {
  return within(screen.getByRole('listitem', { name }));
}

describe('Itens repetidos entre mods', () => {
  it('lista os materiais com os IDs, quem gera minério, a evidência e a solução; axe', async () => {
    const { container } = open(makeDuplicates());
    await heading('Itens repetidos entre mods');
    expect(await screen.findByRole('heading', { name: /Materiais repetidos 2/ })).toBeDefined();
    expect(screen.getByText(/Lido dos arquivos dos mods no último teste, /)).toBeDefined();

    const solution = within(screen.getByRole('region', { name: 'Solução para Forge 1.20.1' }));
    expect(solution.getByText(/faz os mods usarem um item só/)).toBeDefined();
    expect(solution.getByText(/Nesta versão ele não unifica a geração de minério/)).toBeDefined();

    const lead = card('Chumbo');
    expect(lead.getByText('3 mods têm o próprio lingote · 2 geram minério')).toBeDefined();
    expect(lead.getByText('Ver os 3 mods')).toBeDefined();
    expect(lead.getByText('mekanism:ingot_lead')).toBeDefined();
    expect(lead.getAllByText('gera minério')).toHaveLength(2);
    expect(lead.getAllByText('só item')).toHaveLength(1);
    expect(lead.getByText(/^Como sabemos:/).closest('.dup__ev')?.textContent).toBe(
      'Como sabemos: tag forge:ingots/lead nos jars de 3 mods; minério em worldgen/configured_feature do Mekanism e do Thermal Foundation · confiança: certa',
    );
    expect(
      lead.getByText(
        /o AlmostUnified faz as receitas usarem um lingote só\. Nesta versão, os 2 minérios continuam aparecendo/,
      ),
    ).toBeDefined();

    const tin = card('Estanho');
    expect(tin.getByText('2 mods têm o próprio lingote · só 1 gera minério')).toBeDefined();
    expect(tin.getByText(/e esconde o outro no JEI\./)).toBeDefined();
    // Só o primeiro começa aberto.
    expect(container.querySelectorAll('details.dup__mods[open]')).toHaveLength(1);
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('CA-T32-05: é um conselho: sem erro nem aviso, e Problemas não o conta', async () => {
    const { container, callsOf } = open(makeDuplicates(), {
      diagnostics_report_get: () => makeReport({ findings: [WRONG_SIDE] }),
    });
    await screen.findByRole('listitem', { name: 'Chumbo' }, FIRST_PAINT);
    expect(card('Chumbo').getByText('Conselho')).toBeDefined();
    const page = container.querySelector('.dups-page');
    expect(page?.querySelector('[class*="danger"], [class*="warn"]')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    // No menu, Problemas conta só o aviso do relatório: os 2 materiais repetidos não entram.
    const section = screen.getByRole('link', { name: /^Problemas/, current: 'page' });
    await waitFor(() => {
      expect(section.querySelector('.count')?.textContent).toBe('1');
    });
    // E o Testar continua disponível no cabeçalho.
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Testar' }).disabled).toBe(false);
    expect(callsOf('duplicates_run')).toHaveLength(0);
  });

  it('CA-T32-03: "Adicionar AlmostUnified" abre o fluxo normal de adicionar', async () => {
    const plan = deferred<never>();
    const { user, callsOf } = open(makeDuplicates(), { add_plan: () => plan.promise });
    await screen.findByRole('listitem', { name: 'Chumbo' }, FIRST_PAINT);
    const [first] = screen.getAllByRole('button', { name: 'Adicionar AlmostUnified' });
    if (!first) throw new Error('sem o botão');
    await user.click(first);
    expect(await screen.findByRole('dialog', { name: /AlmostUnified/ })).toBeDefined();
    await waitFor(() => {
      expect(callsOf('add_plan')).toHaveLength(1);
    });
    expect(JSON.stringify(callsOf('add_plan')[0]?.args)).toContain('sdaSaQEz');
  });

  it('CA-T32-03: com o AlmostUnified no pack, a linha vira "Unificado pelo AlmostUnified"', async () => {
    const { container } = open(
      makeDuplicates({
        materials: [makeMaterial({ unified: true }), makeTin({ unified: true })],
        solution: {
          type: 'installed',
          unifier: ALMOST_UNIFIED,
          item: 'mods/almostunified.pw.toml',
          version: '0.9.4',
          configDir: 'config/almostunified',
          configFile: 'config/almostunified/unify.json',
          ore: 'unsupported',
        },
      }),
    );
    expect(
      await screen.findByText('O AlmostUnified 0.9.4 está no pack.', undefined, FIRST_PAINT),
    ).toBeDefined();
    expect(
      screen.getByText(
        'Ele faz os mods usarem um item só para os 2 materiais abaixo. A config fica em config/almostunified/. Nesta versão ele não unifica a geração de minério.',
      ),
    ).toBeDefined();
    const config = screen.getByRole<HTMLAnchorElement>('link', { name: 'Abrir a config' });
    expect(decodeURIComponent(config.href)).toContain('config/almostunified/unify.json');
    expect(card('Chumbo').getByText('Unificado pelo AlmostUnified')).toBeDefined();
    expect(
      card('Chumbo').getByText(
        'As receitas usam um lingote só. Os 2 minérios continuam aparecendo no mundo: desligue um na config do mod.',
      ),
    ).toBeDefined();
    expect(
      card('Estanho').getByText('As receitas usam um lingote só e o outro fica escondido no JEI.'),
    ).toBeDefined();
    expect(screen.queryByRole('button', { name: /^Adicionar AlmostUnified/ })).toBeNull();
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('CA-T32-03: 1.12.2 com a leitura aproximada e o UniDict; axe', async () => {
    const { container } = open(makeLegacyDuplicates());
    expect(
      await screen.findByText(
        'No Minecraft 1.12.2 a leitura é aproximada.',
        undefined,
        FIRST_PAINT,
      ),
    ).toBeDefined();
    const solution = within(screen.getByRole('region', { name: 'Solução para Forge 1.12.2' }));
    expect(
      solution.getByText('Está sem atualização desde 2021 e não mexe na geração de minério.'),
    ).toBeDefined();
    const copper = card('Cobre');
    expect(copper.getByText('2 mods têm o próprio lingote · leitura provável')).toBeDefined();
    expect(copper.getByText(/^Como sabemos:/).closest('.dup__ev')?.textContent).toBe(
      'Como sabemos: nome ingotCopper nos arquivos de idioma de 2 mods · confiança: provável',
    );
    expect(copper.getByText('Sugestão para Minecraft 1.12.2:')).toBeDefined();
    expect(copper.getByRole('button', { name: 'Adicionar UniDict' })).toBeDefined();
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('CA-T32-03: sem unificador para a versão, lista os materiais sem sugerir nenhum', async () => {
    open(makeDuplicates({ minecraft: '1.16.5', solution: { type: 'none' } }));
    await screen.findByRole('listitem', { name: 'Chumbo' }, FIRST_PAINT);
    expect(screen.queryByRole('button', { name: /^Adicionar (AlmostUnified|UniDict)/ })).toBeNull();
    expect(screen.queryByText('Sugestão:')).toBeNull();
  });

  it('no Fabric, o minério é provável', async () => {
    const probable = makeMaterial({
      mods: [
        makeMaterialMod({ ore: 'probable', oreFile: 'a.json' }),
        makeMaterialMod({ namespace: 'b', name: 'B', ore: 'probable', oreFile: 'b.json' }),
      ],
      itemMods: 2,
    });
    open(makeDuplicates({ materials: [probable] }, { loader: 'fabric' }));
    await screen.findByRole('listitem', { name: 'Chumbo' }, FIRST_PAINT);
    expect(card('Chumbo').getAllByText('provavelmente gera minério')).toHaveLength(2);
    expect(
      card('Chumbo').getByText('2 mods têm o próprio lingote · 2 provavelmente geram minério'),
    ).toBeDefined();
  });

  it('antes da primeira verificação: explica e oferece "Verificar agora", com o progresso; axe', async () => {
    const done = deferred<DuplicatesView | null>();
    let saved: DuplicatesView | null = null;
    const { container, user, emit, packId } = open(null, {
      duplicates_get: () => saved,
      duplicates_run: () => done.promise,
    });
    expect(await screen.findByText('Ainda não verificado.', undefined, FIRST_PAINT)).toBeDefined();
    expect(await axePage(container)).toHaveNoViolations();
    await user.click(screen.getByRole('button', { name: 'Verificar agora' }));
    expect(await screen.findByRole('button', { name: 'Verificando…' })).toBeDefined();
    const operation: OperationSnapshot = makeOperation({
      kind: 'duplicates.read',
      packId,
      cancellable: false,
      progress: { current: 62, total: 124, unit: 'items' },
    });
    await emit('operation-updated', operation);
    const bar = await screen.findByRole('progressbar', {
      name: /Lendo as tags de material de 124 mods/,
    });
    expect(bar.getAttribute('aria-valuenow')).toBe('50');
    expect(
      screen.getByText('Só os arquivos dos mods são lidos. O jogo não é aberto.'),
    ).toBeDefined();
    saved = makeDuplicates({}, { origin: 'check' });
    await emit('operation-updated', {
      ...operation,
      state: 'succeeded',
      finishedAtMs: operation.startedAtMs + 1,
      revision: 2,
    });
    done.resolve(saved);
    // O resultado toma o lugar da explicação.
    expect(await screen.findByRole('listitem', { name: 'Chumbo' })).toBeDefined();
    expect(screen.getByText(/^Lido dos arquivos dos mods (hoje|ontem|\d)/)).toBeDefined();
    expect(screen.queryByText('Ainda não verificado.')).toBeNull();
    expect(screen.getByRole('button', { name: 'Verificar agora' })).toBeDefined();
  });

  it('nada repetido: diz o que foi conferido; axe', async () => {
    const { container } = open(makeDuplicates({ materials: [] }));
    expect(
      await screen.findByText(
        'Nenhum material repetido entre os mods do pack.',
        undefined,
        FIRST_PAINT,
      ),
    ).toBeDefined();
    expect(screen.getByText(/foram conferidos nos 124 mods\./)).toBeDefined();
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('erro ao ler: o que falhou e "Tentar de novo", que lê de novo', async () => {
    let fail = true;
    const { user } = open(null, {
      duplicates_get: () =>
        fail ? ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' })) : makeDuplicates(),
    });
    const retry = await screen.findByRole('button', { name: 'Tentar de novo' }, FIRST_PAINT);
    expect(screen.getByText('Não foi possível ler os itens repetidos.')).toBeDefined();
    fail = false;
    await user.click(retry);
    expect(await screen.findByRole('listitem', { name: 'Chumbo' })).toBeDefined();
  });
});
