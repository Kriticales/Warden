/**
 * Página "Manutenção dos mods" (SPEC T29) e a marca e o filtro na lista de Mods, no app inteiro
 * com o backend simulado.
 */
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { InventoryItem, MaintenanceReport, ModUpdateReport } from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { deferred, type Handler } from '../../test/backend';
import { renderApp } from '../../test/render';
import { makeInventory } from '../pack-editor/editor.fixtures';
import { editorBackend } from '../pack-editor/testing';
import {
  ABANDONED,
  BORDERS,
  CHECKED_AT,
  CLUMPS,
  CREATE,
  GONE,
  makeMaintenanceItem,
  makeMaintenanceReport,
  NO_LATEST,
  PROJECT_REMOVED,
  REMOVED_FILE,
  STALE,
  STALE_DATE,
  XAERO,
} from './maintenance.fixtures';
import type * as ReplacementEntry from './replacement-entry';

/** A busca de substitutos é da W-05: aqui ela é ligada e desligada por teste. */
const replacement = vi.hoisted(() => ({
  current: null as typeof ReplacementEntry.ReplacementAction,
}));
vi.mock('./replacement-entry', () => ({
  get ReplacementAction() {
    return replacement.current;
  },
}));

beforeEach(() => {
  replacement.current = null;
});

const MODS: InventoryItem[] = [XAERO, CLUMPS, GONE, BORDERS, CREATE];

function fullReport(): MaintenanceReport {
  return makeMaintenanceReport(
    [
      makeMaintenanceItem(XAERO, REMOVED_FILE),
      makeMaintenanceItem(CLUMPS, ABANDONED),
      makeMaintenanceItem(GONE, PROJECT_REMOVED, { latestFile: null }),
      makeMaintenanceItem(BORDERS, STALE, { latestFile: STALE_DATE }),
      makeMaintenanceItem(CREATE, NO_LATEST),
    ],
    { local: 4 },
  );
}

async function openPage(report: MaintenanceReport, handlers: Record<string, Handler> = {}) {
  const { url, backend } = editorBackend({
    inventory: makeInventory(MODS),
    handlers: { maintenance_check: () => report, ...handlers },
  });
  renderApp(`${url}/problemas/manutencao`);
  await screen.findByRole(
    'heading',
    { level: 1, name: 'Manutenção dos mods' },
    { timeout: 10_000 },
  );
  return { backend, url };
}

const group = (name: RegExp) => screen.findByRole('region', { name });
const rowOf = (name: string) => {
  const row = screen.getByText(name, { exact: false, selector: '.mtn-file__name' }).closest('li');
  if (!row) throw new Error(`sem linha: ${name}`);
  return within(row);
};

describe('Manutenção dos mods', () => {
  it('agrupa do mais grave para o menos, com a frase e o "Como sabemos"', async () => {
    await openPage(fullReport());
    await group(/^Arquivo removido 1 · erro: impede publicar$/);
    expect(screen.getAllByRole('heading', { level: 2 }).map((node) => node.textContent)).toEqual([
      'Arquivo removido 1 · erro: impede publicar',
      'Removido da plataforma 1 · aviso',
      'Arquivado pelo autor 1 · aviso',
      'Sem atualização há mais de 18 meses 1 · informação',
      'Sem versão para o Minecraft mais novo 1 · informação, não tira pontos',
    ]);

    const xaero = rowOf("Xaero's Minimap");
    expect(xaero.getByText('Arquivo removido da CurseForge')).toBeDefined();
    expect(xaero.getByText('Os jogadores não vão conseguir baixar este mod.')).toBeDefined();
    expect(
      xaero.getByText(
        /A CurseForge não devolveu o arquivo Xaeros_Minimap_24\.6\.1\.jar no lote de arquivos pedido hoje, às 14:02\./,
      ),
    ).toBeDefined();

    expect(rowOf('Clumps').getByText('Marcado como abandonado')).toBeDefined();
    expect(
      rowOf('Clumps').getByText(
        'A CurseForge informa o projeto Clumps como abandonado. Consultado hoje, às 14:02.',
      ),
    ).toBeDefined();
    expect(rowOf('Old Gadgets').getByText('Removido do Modrinth')).toBeDefined();
    expect(rowOf('Item Borders').getByText('Sem atualização há 1 ano e 8 meses')).toBeDefined();
    expect(screen.getByText('Vai até o 1.21.1')).toBeDefined();
    expect(
      screen.getByText('Verificado ao abrir o pack, hoje, às 14:02 · Modrinth e CurseForge'),
    ).toBeDefined();
    expect(screen.getByText(/Os 4 arquivos do computador ou de links/)).toBeDefined();
  });

  it('só as informações têm "Ignorar neste pack"; o substituto é da W-05', async () => {
    await openPage(fullReport());
    await group(/^Arquivo removido/);
    expect(screen.getAllByRole('button', { name: 'Remover do pack' })).toHaveLength(4);
    expect(screen.getAllByRole('button', { name: 'Ignorar neste pack' })).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Procurar substituto' })).toBeNull();
  });

  it('mostra "Procurar substituto" em cada mod com problema quando a busca existe', async () => {
    replacement.current = ({ name }) => (
      <button type="button" data-mod={name}>
        Procurar substituto
      </button>
    );
    await openPage(fullReport());
    await group(/^Arquivo removido/);
    expect(screen.getAllByRole('button', { name: 'Procurar substituto' })).toHaveLength(4);
  });

  it('oferece a versão nova para o arquivo que saiu', async () => {
    const updates: ModUpdateReport = {
      checkedAt: new Date(CHECKED_AT).toISOString(),
      available: 1,
      items: [
        {
          key: XAERO.key,
          path: XAERO.path,
          name: XAERO.name,
          source: XAERO.source,
          current: XAERO.version,
          status: 'available',
          currentId: XAERO.sourceVersionId,
          newVersion: {
            id: '101',
            number: '24.6.2',
            channel: 'release',
            published: '2026-09-18T12:00:00Z',
          },
          reason: null,
          detail: null,
        },
      ],
    };
    await openPage(fullReport(), { updates_report: () => updates, updates_check: () => updates });
    await group(/^Arquivo removido/);
    const xaero = rowOf("Xaero's Minimap");
    expect(await xaero.findByRole('button', { name: 'Atualizar para 24.6.2' })).toBeDefined();
    expect(xaero.getByText('Último arquivo do projeto: 24.6.2, de 18/09/2026')).toBeDefined();
    expect(xaero.getByText(/O projeto continua no ar, com uma versão mais nova\./)).toBeDefined();
  });

  it('"Ignorar neste pack" esconde a linha, que dá para mostrar e trazer de volta', async () => {
    let ignored = false;
    const report = () =>
      makeMaintenanceReport([
        makeMaintenanceItem(BORDERS, STALE, { latestFile: STALE_DATE, ignored }),
      ]);
    const { backend } = await openPage(report(), {
      maintenance_check: report,
      diagnostics_ignore: (args) => {
        ignored = args.ignored === true;
        return null;
      },
    });
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Ignorar neste pack' }));

    expect(await screen.findByText('1 aviso ignorado por você neste pack')).toBeDefined();
    expect(screen.queryByText('Item Borders')).toBeNull();
    expect(backend.callsOf('diagnostics_ignore')[0]?.args).toMatchObject({
      findingId: `I_MAINT_STALE|${BORDERS.path}`,
      ignored: true,
    });
    // Com um ignorado, a tela não afirma que todos foram atualizados nos últimos 18 meses.
    expect(screen.queryByText(/foi atualizado nos últimos 18 meses/)).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Mostrar os ignorados' }));
    expect(rowOf('Item Borders').getByText('ignorado por você')).toBeDefined();
    await user.click(rowOf('Item Borders').getByRole('button', { name: 'Voltar a mostrar' }));
    await waitFor(() => {
      expect(screen.queryByText(/ignorado por você neste pack/)).toBeNull();
    });
  });

  it('enquanto consulta, diz o que está consultando', async () => {
    const answer = deferred();
    await openPage(fullReport(), { maintenance_check: () => answer.promise });
    expect(
      await screen.findByText('Consultando o Modrinth e a CurseForge sobre 5 mods'),
    ).toBeDefined();
    answer.resolve(fullReport());
    expect(await group(/^Arquivo removido/)).toBeDefined();
  });

  it('"Verificar agora" consulta de novo', async () => {
    const { backend } = await openPage(fullReport());
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'Verificar agora' }));
    expect(
      await screen.findByText('Verificado hoje, às 14:02 · Modrinth e CurseForge'),
    ).toBeDefined();
    expect(backend.callsOf('maintenance_check').at(-1)?.args).toMatchObject({ force: true });
  });

  it('tudo em dia', async () => {
    await openPage(
      makeMaintenanceReport([makeMaintenanceItem(XAERO), makeMaintenanceItem(CREATE)]),
    );
    expect(await screen.findByText('Nenhum mod com problema de manutenção.')).toBeDefined();
    expect(
      screen.getByText(
        'Os 2 mods continuam nas plataformas e foram atualizados nos últimos 18 meses.',
      ),
    ).toBeDefined();
  });

  it('sem internet: o Modrinth guardado, com a data, e a CurseForge sem verificar', async () => {
    const yesterday = new Date(CHECKED_AT);
    yesterday.setDate(yesterday.getDate() - 1);
    yesterday.setHours(21, 40);
    await openPage(
      makeMaintenanceReport(
        [
          makeMaintenanceItem(BORDERS, STALE, {
            latestFile: STALE_DATE,
            checkedAtMs: yesterday.getTime(),
          }),
          makeMaintenanceItem(XAERO, null, { checkedAtMs: null, latestFile: null }),
        ],
        { modrinth: { kind: 'offline' }, curseforge: { kind: 'offline' } },
      ),
    );
    expect(
      await screen.findByText(
        'Sem internet. Mostrando o resultado do Modrinth de ontem, às 21:40.',
      ),
    ).toBeDefined();
    expect(screen.getByText(/então o mod da CurseForge fica sem verificação/)).toBeDefined();
    expect(
      screen.getByText('Modrinth: verificado ontem, às 21:40 · CurseForge: não verificado agora'),
    ).toBeDefined();
    expect(await group(/^Não verificado agora 1 · mods da CurseForge$/)).toBeDefined();
    expect(rowOf("Xaero's Minimap").getByText('Sem conexão com a CurseForge')).toBeDefined();
    expect(screen.getByRole('button', { name: 'Tentar de novo' })).toBeDefined();
  });

  it('sem a chave da CurseForge: diz o que ficou sem verificar e leva às Configurações', async () => {
    await openPage(
      makeMaintenanceReport(
        [
          makeMaintenanceItem(CREATE),
          makeMaintenanceItem(XAERO, null, { checkedAtMs: null, latestFile: null }),
        ],
        { curseforge: { kind: 'missingKey' } },
      ),
    );
    expect(
      await screen.findByText('Sem a chave da CurseForge, o mod da CurseForge não foi verificado.'),
    ).toBeDefined();
    expect(screen.getByText('Os mods do Modrinth foram verificados normalmente.')).toBeDefined();
    expect(screen.getByRole('link', { name: 'Abrir Configurações' })).toHaveProperty(
      'pathname',
      '/configuracoes',
    );
    expect(rowOf("Xaero's Minimap").getByText('Falta a chave da CurseForge')).toBeDefined();
  });

  it('passa no axe', async () => {
    await openPage(fullReport());
    await group(/^Arquivo removido/);
    expect(await axePage(document.body)).toHaveNoViolations();
  });
});

describe('manutenção na lista de Mods', () => {
  async function openMods() {
    const { url } = editorBackend({
      inventory: makeInventory(MODS),
      handlers: { maintenance_check: () => fullReport() },
    });
    renderApp(url);
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
  }

  it('marca o que pede atenção; "sem versão nova" fica só no filtro', async () => {
    await openMods();
    expect(await screen.findByText('Marcado como abandonado')).toBeDefined();
    expect(screen.queryByText('Vai até o 1.21.1')).toBeNull();

    const user = userEvent.setup();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Mostrar' }), 'maintenance');
    expect(screen.getByRole('option', { name: 'Sem manutenção (5)' })).toBeDefined();
    expect(screen.getByRole('button', { name: 'Create' })).toBeDefined();
  });
});
