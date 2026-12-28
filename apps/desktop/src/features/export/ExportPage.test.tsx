/**
 * Seção Exportar (SPEC T19) no app inteiro, com o backend simulado. A conformidade da saída
 * (CA-T19-01 e CA-T19-02) é provada no Rust (`warden-export`) e no E2E; aqui ficam a tela, os
 * alertas, "Excluir do pack", a limpeza da higiene (CA-T19-03) e o fluxo de Exportar.
 */
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { ExportPreview, PreviewFile } from '../../lib/ipc/bindings';
import { axePage } from '../../test/axe';
import { deferred, ipcError } from '../../test/backend';
import { makeAppError, makeHygieneFinding, makeOperation, nextPackId } from '../../test/factories';
import { renderApp } from '../../test/render';
import { editorBackend } from '../pack-editor/testing';
import type * as Model from './model';
import { buildTree, canExclude } from './model';
import { useExportResults } from './results';

// As contas de verdade, com um contador: provam o que a tela refaz.
vi.mock('./model', async (importOriginal) => {
  const model = await importOriginal<typeof Model>();
  return {
    ...model,
    buildTree: vi.fn(model.buildTree),
    canExclude: vi.fn(model.canExclude),
  };
});

function file(path: string, overrides: Partial<PreviewFile> = {}): PreviewFile {
  const reference = path.endsWith('.pw.toml');
  return {
    path,
    bytes: reference ? 400 : 2048,
    reference,
    local: !reference && path !== 'pack.toml' && path !== 'index.toml',
    config: path.startsWith('config/'),
    alerts: [],
    ...overrides,
  };
}

function makePreview(overrides: Partial<ExportPreview> = {}): ExportPreview {
  const files = [
    file('config/create.toml'),
    file('config/jei/jei-client.ini'),
    file('index.toml'),
    file('mods/jei.pw.toml'),
    file('mods/sodium.pw.toml'),
    file('pack.toml'),
  ];
  return {
    files,
    folders: [
      { path: 'config', files: 2, bytes: 4096 },
      { path: 'mods', files: 2, bytes: 800 },
    ],
    bytes: files.reduce((sum, f) => sum + f.bytes, 0),
    references: 2,
    preflight: { hygiene: [], unsavedChanges: false, diagnosticErrors: null },
    ...overrides,
  };
}

type Options = NonNullable<Parameters<typeof editorBackend>[0]>;

afterEach(() => {
  useExportResults.setState({ results: {}, visible: null });
});

async function openExport(handlers: Options['handlers'] = {}, pack: Options['pack'] = {}) {
  const { backend, row, url } = editorBackend({
    pack,
    handlers: { export_preview: () => makePreview(), ...handlers },
  });
  renderApp(`${url}/exportar`);
  await screen.findByRole('heading', { level: 1, name: 'Exportar' }, { timeout: 10_000 });
  await screen.findByRole('heading', { name: '3. O que vai no pack' });
  return { backend, row };
}

describe('Exportar (T19)', () => {
  it('mostra antes de exportar, formato e a árvore com contagem e tamanho por pasta; axe', async () => {
    const { backend } = await openExport();

    expect(backend.callsOf('export_preview')[0]?.args.source).toEqual({ kind: 'current' });
    expect(
      screen.getByText(
        'Nenhum arquivo que não deveria ir para quem joga (registros, cópias de segurança, caches).',
      ),
    ).toBeDefined();
    expect(
      screen.getByText('Sem alterações não salvas: a exportação é igual à última versão salva.'),
    ).toBeDefined();
    expect(screen.getByRole('radio', { name: /^Pasta packwiz/ })).toHaveProperty('checked', true);
    expect(screen.getByRole('radio', { name: /^Arquivo .zip do pack packwiz/ })).toBeDefined();

    const tree = screen.getByRole('region', { name: '3. O que vai no pack' });
    expect(tree.textContent).toContain('pack.toml · index.toml');
    expect(tree.textContent).toContain('config/2 arquivos, 4,0 KB');
    expect(tree.textContent).toContain('mods/2 referências (os .jar não vão: quem joga baixa)');
    expect(tree.textContent).toContain('6 arquivos');
    // Sem alertas, o painel "pedem atenção" não aparece.
    expect(screen.queryByRole('region', { name: /pedem? atenção/ })).toBeNull();

    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('a seção Exportar fica habilitada no menu do pack e marcada como atual', async () => {
    await openExport();
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    const link = within(menu).getByRole('link', { name: /Exportar/ });
    expect(link.getAttribute('aria-current')).toBe('page');
  });

  it('cada alerta da prévia tem a sua frase, e a higiene usa o motivo de Abrir pack', async () => {
    const big = file('mods/modelos.zip', {
      bytes: 30 * 1024 * 1024,
      alerts: [{ kind: 'largeFile' }],
    });
    const options = file('options.txt', {
      alerts: [{ kind: 'optionsOverridesPreferences' }, { kind: 'looseRootFile' }],
    });
    const backup = file('config/create.toml.bak', {
      alerts: [
        { kind: 'hygiene', cause: { kind: 'pattern', pattern: '*.bak', group: 'anyDepth' } },
      ],
    });
    await openExport({
      export_preview: () =>
        makePreview({ files: [file('index.toml'), file('pack.toml'), big, options, backup] }),
    });

    const panel = screen.getByRole('region', { name: '3 arquivos pedem atenção' });
    const text = panel.textContent;
    expect(text).toContain('Arquivo grande (mais de 20 MB): quem joga vai baixar tudo isso.');
    expect(text).toContain(
      'Substitui as preferências de quem já joga (teclas, gráficos, som) a cada atualização.',
    );
    expect(text).toContain(
      'Arquivo solto na raiz do pack: confira se ele deveria mesmo ir para quem joga.',
    );
    expect(text).toContain('Parece não ser para quem joga: ');
    // Os soltos na raiz aparecem na árvore, abertos.
    const tree = screen.getByRole('region', { name: '3. O que vai no pack' });
    expect(tree.textContent).toContain('Na raiz do pack');
  });

  it('Excluir do pack mostra a linha do .packwizignore e chama export_exclude', async () => {
    const user = userEvent.setup();
    const options = file('options.txt', { alerts: [{ kind: 'optionsOverridesPreferences' }] });
    let excluded = false;
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({
          files: excluded
            ? [file('index.toml'), file('pack.toml')]
            : [file('index.toml'), file('pack.toml'), options],
        }),
      export_exclude: () => {
        excluded = true;
        return null;
      },
    });

    const panel = screen.getByRole('region', { name: '1 arquivo pede atenção' });
    await user.click(within(panel).getByRole('button', { name: 'Excluir do pack: options.txt' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Excluir do pack' });
    expect(within(dialog).getByText('/options.txt')).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Excluir do pack' }));

    await waitFor(() => {
      expect(backend.callsOf('export_exclude')[0]?.args).toMatchObject({ path: 'options.txt' });
    });
    await waitFor(() => {
      expect(screen.queryByRole('region', { name: '1 arquivo pede atenção' })).toBeNull();
    });
    expect(await screen.findByText('Excluído do pack: options.txt')).toBeDefined();
  });

  it('excluir uma pasta inteira grava a regra com barra no fim', async () => {
    const user = userEvent.setup();
    const { backend } = await openExport({ export_exclude: () => null });
    await user.click(screen.getByText('config/'));
    await user.click(
      await screen.findByRole('button', { name: 'Excluir a pasta config/ do pack' }),
    );
    const dialog = await screen.findByRole('alertdialog', { name: 'Excluir do pack' });
    expect(within(dialog).getByText('/config/')).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Excluir do pack' }));
    await waitFor(() => {
      expect(backend.callsOf('export_exclude')[0]?.args).toMatchObject({ path: 'config' });
    });
  });

  it('pasta fechada não monta as linhas dos arquivos; abrir mostra todas', async () => {
    const user = userEvent.setup();
    const many = Array.from({ length: 300 }, (_, n) => file(`config/opcao-${String(n)}.toml`));
    await openExport({
      export_preview: () =>
        makePreview({
          files: [file('index.toml'), file('pack.toml'), file('servers.dat'), ...many],
          folders: [{ path: 'config', files: 300, bytes: 300 * 2048 }],
        }),
    });
    const tree = screen.getByRole('region', { name: '3. O que vai no pack' });
    // Só o arquivo solto na raiz, que começa aberta; a contagem da pasta fechada não muda.
    expect(tree.querySelectorAll('li')).toHaveLength(1);
    expect(tree.textContent).toContain('config/300 arquivos');

    await user.click(within(tree).getByText('config/'));
    expect(await within(tree).findByText('opcao-299.toml')).toBeDefined();
    // Os 300 arquivos, "Excluir a pasta" e o solto na raiz.
    expect(tree.querySelectorAll('li')).toHaveLength(302);

    await user.click(within(tree).getByText('config/'));
    await waitFor(() => {
      expect(tree.querySelectorAll('li')).toHaveLength(1);
    });
  });

  it('abrir e fechar o diálogo Excluir não refaz a árvore nem as linhas', async () => {
    const user = userEvent.setup();
    const options = file('options.txt', { alerts: [{ kind: 'looseRootFile' }] });
    await openExport({
      export_preview: () =>
        makePreview({ files: [file('index.toml'), file('pack.toml'), options] }),
    });
    const tree = screen.getByRole('region', { name: '3. O que vai no pack' });
    const name = 'Excluir do pack: options.txt';
    const button = within(tree).getByRole('button', { name });

    vi.mocked(buildTree).mockClear();
    vi.mocked(canExclude).mockClear();
    await user.click(button);
    const dialog = await screen.findByRole('alertdialog', { name: 'Excluir do pack' });
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => {
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
    expect(buildTree).not.toHaveBeenCalled();
    expect(canExclude).not.toHaveBeenCalled();
    // Dica do próprio navegador: um Tooltip por linha pesa num pack grande.
    expect(button.title).toBe(name);
  });

  it('CA-T19-03: crash-reports/x.txt aparece na higiene e some depois de Limpar', async () => {
    const user = userEvent.setup();
    let cleaned = false;
    const crash = makeHygieneFinding({
      path: 'crash-reports/x.txt',
      inIndex: false,
      bytes: 120,
      reasons: [{ kind: 'pattern', pattern: 'crash-reports/', group: 'runtime' }],
    });
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({
          preflight: {
            hygiene: cleaned ? [] : [crash],
            unsavedChanges: true,
            diagnosticErrors: null,
          },
        }),
      pack_hygiene_fix: () => {
        cleaned = true;
        return ['crash-reports/x.txt'];
      },
    });

    expect(
      screen.getByText('1 arquivo na pasta do pack não deveria ir para quem joga.', {
        exact: false,
      }),
    ).toBeDefined();
    expect(screen.getByText(/Há alterações não salvas/)).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    expect(within(dialog).getByText('crash-reports/x.txt')).toBeDefined();
    await user.click(within(dialog).getByRole('button', { name: 'Limpar 1 arquivo' }));

    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix')[0]?.args).toMatchObject({
        paths: ['crash-reports/x.txt'],
      });
    });
    expect(
      await screen.findByText(
        'Nenhum arquivo que não deveria ir para quem joga (registros, cópias de segurança, caches).',
      ),
    ).toBeDefined();
  });

  it('falha parcial do Limpar: conta e envia só o que ainda falta; Tentar de novo repete a lista', async () => {
    const user = userEvent.setup();
    const backup = makeHygieneFinding({ path: 'config/create.toml.bak' });
    const crashes = makeHygieneFinding({ path: 'crash-reports', isDir: true, inIndex: false });
    let left = [backup, crashes];
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({
          preflight: { hygiene: left, unsavedChanges: false, diagnosticErrors: null },
        }),
      pack_hygiene_fix: () => {
        left = [crashes];
        return ipcError(
          makeAppError(
            { domain: 'project', code: 'TRASH_FAILED' },
            { params: { path: 'crash-reports' } },
          ),
        );
      },
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    await user.click(within(dialog).getByRole('button', { name: 'Limpar 2 arquivos' }));

    expect((await within(dialog).findByRole('alert')).textContent).toContain(
      'Não foi possível mandar crash-reports para a Lixeira.',
    );
    // Só o que ainda está na pasta.
    const paths = () => backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths);
    const button = within(dialog).getByRole('button', { name: 'Limpar 1 arquivo' });
    // A mesma lista: com os que já saíram, o Rust ainda corrige o índice se for preciso.
    await user.click(within(dialog).getByRole('button', { name: 'Tentar de novo' }));
    await within(dialog).findByRole('button', { name: 'Tentar de novo' });
    expect(paths()).toEqual([
      [backup.path, 'crash-reports'],
      [backup.path, 'crash-reports'],
    ]);
    await user.click(button);
    await waitFor(() => {
      expect(paths()).toHaveLength(3);
    });
    expect(paths()[2]).toEqual(['crash-reports']);
  });

  it('nova tentativa sem nada a limpar fecha o diálogo sem aviso de "0 arquivo"', async () => {
    const user = userEvent.setup();
    const backup = makeHygieneFinding({ path: 'config/create.toml.bak' });
    const crashes = makeHygieneFinding({ path: 'crash-reports', isDir: true, inIndex: false });
    let left = [backup, crashes];
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({
          preflight: { hygiene: left, unsavedChanges: false, diagnosticErrors: null },
        }),
      pack_hygiene_fix: () => {
        // O que sobrou para repetir já saiu na primeira: o Rust só confere o índice.
        if (left.length === 1) return [];
        left = [crashes];
        return ipcError(
          makeAppError(
            { domain: 'project', code: 'TRASH_FAILED' },
            { params: { path: 'crash-reports' } },
          ),
        );
      },
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    await user.click(within(dialog).getByRole('button', { name: 'Limpar 2 arquivos' }));
    const retry = await within(dialog).findByRole('button', { name: 'Tentar de novo' });
    await user.click(within(dialog).getByRole('checkbox', { name: 'Limpar crash-reports' }));
    await user.click(retry);

    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
      [backup.path, 'crash-reports'],
      [backup.path],
    ]);
    expect(screen.queryByText(/^0 arquivos? limpo/)).toBeNull();
  });

  it('não fecha a limpeza no meio, para a falha da Lixeira aparecer, e reabre sem o erro antigo', async () => {
    const user = userEvent.setup();
    const crashes = makeHygieneFinding({ path: 'crash-reports', isDir: true, inIndex: false });
    const fix = deferred<string[]>();
    await openExport({
      export_preview: () =>
        makePreview({
          preflight: { hygiene: [crashes], unsavedChanges: false, diagnosticErrors: null },
        }),
      pack_hygiene_fix: () => fix.promise,
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    await user.click(within(dialog).getByRole('button', { name: 'Limpar 1 arquivo' }));

    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBe(dialog);
    const cancel = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Cancelar' });
    expect(cancel.disabled).toBe(true);
    await user.click(cancel);
    expect(screen.queryByRole('dialog')).toBe(dialog);

    act(() => {
      fix.fail(
        makeAppError(
          { domain: 'project', code: 'TRASH_FAILED' },
          { params: { path: 'crash-reports' } },
        ),
      );
    });
    const alert = await within(dialog).findByRole('alert');
    expect(alert.textContent).toContain('Não foi possível mandar crash-reports para a Lixeira.');
    // Nesta seção o erro fica abaixo da tabela.
    const table = within(dialog).getByRole('table');
    expect(table.compareDocumentPosition(alert)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);

    // Com a falha à vista, fecha normalmente.
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const reopened = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    expect(within(reopened).queryByRole('alert')).toBeNull();
  });

  it('CA-T04-07: mundos e capturas de tela vêm desmarcados e só saem se a pessoa marcar', async () => {
    const user = userEvent.setup();
    const hygiene = [
      makeHygieneFinding({ path: 'config/create.toml.bak' }),
      makeHygieneFinding({ path: 'saves', isDir: true, inIndex: false }),
      makeHygieneFinding({ path: 'screenshots', isDir: true, inIndex: false }),
    ];
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({ preflight: { hygiene, unsavedChanges: false, diagnosticErrors: null } }),
      pack_hygiene_fix: ({ paths }) => paths,
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    const checkbox = (path: string) =>
      within(dialog).getByRole<HTMLInputElement>('checkbox', { name: `Limpar ${path}` });
    expect(checkbox('saves').checked).toBe(false);
    expect(checkbox('screenshots').checked).toBe(false);
    expect(within(dialog).getByRole('button', { name: 'Limpar 1 arquivo' })).toBeDefined();

    await user.click(checkbox('saves'));
    await user.click(within(dialog).getByRole('button', { name: 'Limpar 2 arquivos' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
        ['config/create.toml.bak', 'saves'],
      ]);
    });
  });

  it('CA-T04-07: só com mundos na lista, o botão Limpar fica desligado e sem contagem', async () => {
    const user = userEvent.setup();
    const saves = makeHygieneFinding({ path: 'saves', isDir: true, inIndex: false });
    await openExport({
      export_preview: () =>
        makePreview({
          preflight: { hygiene: [saves], unsavedChanges: false, diagnosticErrors: null },
        }),
    });
    await user.click(screen.getByRole('button', { name: 'Revisar e limpar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    const button = within(dialog).getByRole<HTMLButtonElement>('button', { name: /^Limpar/ });
    expect(button.textContent).toBe('Limpar');
    expect(button.disabled).toBe(true);
  });

  it('Exportar em .zip: chama export_run com o formato e mostra o resultado com Mostrar o arquivo', async () => {
    const user = userEvent.setup();
    const { backend } = await openExport({
      export_run: () => ({
        path: 'D:\\Exportados\\vale-sereno.zip',
        files: ['config/create.toml', 'index.toml', 'pack.toml'],
        bytes: 1300,
      }),
      export_reveal: () => null,
    });

    await user.click(screen.getByRole('radio', { name: /^Arquivo .zip do pack packwiz/ }));
    expect(screen.getByText('A seguir, você escolhe onde salvar o arquivo .zip.')).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));

    const dialog = await screen.findByRole('dialog', { name: 'Pack exportado' });
    expect(backend.callsOf('export_run')[0]?.args).toMatchObject({
      source: { kind: 'current' },
      format: 'zip',
    });
    expect(dialog.textContent).toContain('3 arquivos, 1,3 KB, em D:\\Exportados\\vale-sereno.zip');
    expect(dialog.textContent).toContain('Conferido com o packwiz.');
    await user.click(within(dialog).getByRole('button', { name: 'Mostrar o arquivo' }));
    await waitFor(() => {
      expect(backend.callsOf('export_reveal')[0]?.args).toEqual({
        path: 'D:\\Exportados\\vale-sereno.zip',
      });
    });
  });

  it('fechar o diálogo de destino sem escolher não mostra nada', async () => {
    const user = userEvent.setup();
    const { backend } = await openExport({ export_run: () => null });
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));
    await waitFor(() => {
      expect(backend.callsOf('export_run')).toHaveLength(1);
    });
    expect(screen.queryByRole('dialog', { name: 'Pack exportado' })).toBeNull();
    expect(screen.queryByText('Não foi possível exportar.')).toBeNull();
  });

  it('destino ocupado: a frase do erro explica o que fazer', async () => {
    const user = userEvent.setup();
    await openExport({
      export_run: () => ipcError(makeAppError({ domain: 'export', code: 'DESTINATION_NOT_EMPTY' })),
    });
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));
    expect(await screen.findByText('Não foi possível exportar.')).toBeDefined();
    expect(
      screen.getByText(
        'O destino escolhido já existe. Escolha uma pasta vazia ou um nome de arquivo novo. Nada foi gravado.',
      ),
    ).toBeDefined();
  });

  it('cancelada pela pessoa: sem painel de erro', async () => {
    const user = userEvent.setup();
    await openExport({
      export_run: () => ipcError(makeAppError({ domain: 'core', code: 'CANCELLED' })),
    });
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Exportar…' })).toHaveProperty('disabled', false);
    });
    expect(screen.queryByText('Não foi possível exportar.')).toBeNull();
  });

  it('durante a exportação: progresso e Cancelar pela operação export.run', async () => {
    const user = userEvent.setup();
    const packId = nextPackId();
    const operation = makeOperation({ kind: 'export.run', packId, cancellable: true });
    const { backend } = await openExport(
      { operations_list: () => [operation], operation_cancel: () => null },
      { id: packId },
    );
    expect(screen.getByRole('progressbar', { name: 'Exportando' })).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Exportar…' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => {
      expect(backend.callsOf('operation_cancel')[0]?.args).toEqual({ operationId: operation.id });
    });
  });

  it('com erros no diagnóstico, pede Exportar mesmo assim', async () => {
    const user = userEvent.setup();
    const { backend } = await openExport({
      export_preview: () =>
        makePreview({
          preflight: { hygiene: [], unsavedChanges: false, diagnosticErrors: 2 },
        }),
      export_run: () => null,
    });
    expect(
      screen.getByText('O pack tem 2 erros. Veja em Problemas antes de exportar.'),
    ).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'O pack tem 2 erros.' });
    expect(backend.callsOf('export_run')).toHaveLength(0);
    await user.click(within(dialog).getByRole('button', { name: 'Exportar mesmo assim' }));
    await waitFor(() => {
      expect(backend.callsOf('export_run')).toHaveLength(1);
    });
  });

  it('pack só para leitura: exporta, mas sem Excluir do pack nem limpar', async () => {
    const options = file('options.txt', { alerts: [{ kind: 'looseRootFile' }] });
    await openExport(
      {
        export_preview: () =>
          makePreview({
            files: [file('index.toml'), file('pack.toml'), options],
            preflight: {
              hygiene: [makeHygieneFinding()],
              unsavedChanges: false,
              diagnosticErrors: null,
            },
          }),
      },
      { readOnlyReason: 'newerFormat' },
    );
    expect(screen.getByRole('button', { name: 'Exportar…' })).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Revisar e limpar' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Excluir/ })).toBeNull();
    expect(
      screen.getByText(
        'Este pack está só para leitura: dá para exportar, mas não excluir nem limpar.',
      ),
    ).toBeDefined();
  });
});

describe('o resultado de uma exportação que terminou com a pessoa em outra tela', () => {
  const CASES = [
    {
      name: 'arquivo .zip',
      radio: /^Arquivo .zip do pack packwiz/,
      button: 'Exportar…',
      command: 'export_run',
      title: 'Pack exportado',
      path: 'D:\\Exportados\\vale-sereno.zip',
      handlers: {},
      result: { files: ['pack.toml'], bytes: 1300 },
    },
    {
      name: '.mrpack',
      radio: /^\.mrpack/,
      button: 'Exportar…',
      command: 'export_format_run',
      title: 'Arquivo exportado',
      path: 'D:\\Exportados\\vale-sereno.mrpack',
      handlers: {
        export_format_analyze: () => ({
          format: 'mrpack',
          name: 'Vale Sereno',
          version: '1.4.0',
          references: 2,
          embedded: 0,
          losses: [],
          items: [],
        }),
      },
      result: {
        bytes: 2048,
        swapped: 0,
        validation: { entries: 3, references: 2, overrides: 1, embeddedJars: [] },
      },
    },
    {
      name: 'instância para o Prism',
      radio: /^Instância pronta para o Prism/,
      button: 'Gerar instância…',
      command: 'prism_run',
      title: 'Instância pronta para o Prism gerada',
      path: 'D:\\Exportados\\vale-sereno-prism.mrpack',
      handlers: {
        prism_analyze: () => ({
          version: '1.4.0',
          minecraft: '1.21.1',
          loader: 'fabric 0.16.5',
          modrinth: 2,
          curseforge: 0,
          links: 0,
          overrides: 1,
          untrusted: 0,
          curseforgeKeyMissing: false,
          blocked: [],
          localFiles: [],
        }),
      },
      result: { bytes: 2048, sha256: 'abc123', files: 2, overrides: 1 },
    },
  ];

  function goTo(section: RegExp) {
    const menu = screen.getByRole('navigation', { name: 'Seções do pack' });
    return within(menu).getByRole('link', { name: section });
  }

  async function leave(user: ReturnType<typeof userEvent.setup>) {
    await user.click(goTo(/Histórico/));
    await waitFor(() => {
      expect(screen.queryByRole('heading', { level: 1, name: 'Exportar' })).toBeNull();
    });
  }

  it.each(CASES)(
    '$name: a volta abre no formato, mostra onde ficou e, fechado, não repete',
    async ({ radio, button, command, title, path, handlers, result }) => {
      const user = userEvent.setup();
      const pending = deferred<object>();
      const { backend } = await openExport({ ...handlers, [command]: () => pending.promise });
      await user.click(screen.getByRole('radio', { name: radio }));
      await user.click(await screen.findByRole('button', { name: button }));
      await waitFor(() => {
        expect(backend.callsOf(command)).toHaveLength(1);
      });

      await leave(user);
      await act(async () => {
        pending.resolve({ path, ...result });
        await pending.promise;
      });
      await user.click(goTo(/Exportar/));

      const dialog = await screen.findByRole('dialog', { name: title });
      expect(dialog.textContent).toContain(path);
      // O formato de trás do diálogo é o do resultado (o diálogo esconde a página do leitor).
      expect(screen.getByRole('radio', { name: radio, hidden: true })).toHaveProperty(
        'checked',
        true,
      );
      const [close] = within(dialog).getAllByRole('button', { name: 'Fechar' });
      if (!close) throw new Error('sem o botão Fechar');
      await user.click(close);
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).toBeNull();
      });

      await leave(user);
      await user.click(goTo(/Exportar/));
      await screen.findByRole('radio', { name: radio });
      expect(screen.queryByRole('dialog')).toBeNull();
    },
  );

  it('trocar entre pasta e .zip durante a exportação não perde o resultado', async () => {
    const user = userEvent.setup();
    const pending = deferred<object>();
    const { backend } = await openExport({ export_run: () => pending.promise });
    await user.click(screen.getByRole('button', { name: 'Exportar…' }));
    await waitFor(() => {
      expect(backend.callsOf('export_run')).toHaveLength(1);
    });
    await user.click(screen.getByRole('radio', { name: /^Arquivo .zip do pack packwiz/ }));
    await act(async () => {
      pending.resolve({ path: 'D:\\Exportados\\vale-sereno', files: [], bytes: 0 });
      await pending.promise;
    });
    const dialog = await screen.findByRole('dialog', { name: 'Pack exportado' });
    expect(within(dialog).getByRole('button', { name: 'Abrir pasta' })).toBeDefined();
  });
});
