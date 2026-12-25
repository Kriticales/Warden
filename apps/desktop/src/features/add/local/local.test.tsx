/**
 * Link e arquivo do computador na página Adicionar (P1-11; SPEC T08), com o backend simulado:
 * arquivo achado pelo hash vira referência pelo diálogo de dependências (CA-T08-04, lado da
 * interface), jar de outro loader bloqueado com "Adicionar mesmo assim" (CA-T08-05), `http://`
 * recusado sem nenhum comando (CA-T08-07), links do Modrinth e direto, e arquivos arrastados
 * para a janela (na página e na seção Mods).
 */
import { focusManager } from '@tanstack/react-query';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type {
  AddResult,
  AppError,
  FileReport,
  HashMatch,
  Inventory,
  LocalFileResult,
  ModrinthLinkTarget,
} from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { deferred, ipcError, type Handler } from '../../../test/backend';
import { makeAppError } from '../../../test/factories';
import { renderApp } from '../../../test/render';
import { makeInventory, SODIUM as SODIUM_ITEM } from '../../pack-editor/editor.fixtures';
import { editorBackend } from '../../pack-editor/testing';
import {
  APPLESKIN,
  CATEGORIES,
  makeNode,
  makePage,
  makePlan,
  makePreview,
  makeVersions,
  MODMENU,
} from '../add.fixtures';

const FABRIC = { minecraft: '1.21.1', loader: 'fabric', loaderVersion: '0.16.5' };
const FORGE = { minecraft: '1.20.1', loader: 'forge', loaderVersion: '47.3.0' };

const SODIUM_MATCH: HashMatch = {
  source: 'modrinth',
  projectId: 'AANobbMI',
  versionId: 'SMxNOGZ6',
  title: 'Sodium',
  versionNumber: '0.6.0',
  kind: 'mod',
  compatible: true,
};

function report(overrides: Partial<FileReport> = {}): FileReport {
  return {
    fileName: 'sodium.jar',
    size: 1_258_291,
    sha256: 'a'.repeat(64),
    kind: 'mod',
    archive: true,
    modInfo: {
      id: 'sodium',
      name: 'Sodium',
      version: '0.6.0',
      loaders: ['fabric'],
      minecraft: '1.21.1',
    },
    incompatible: [],
    side: 'client',
    sideNote: null,
    matches: [],
    lookupFailed: [],
    inPack: null,
    ...overrides,
  };
}

function inspected(token: string, fileReport: FileReport): LocalFileResult[] {
  return [{ token, report: fileReport, error: null }];
}

const ADDED: AddResult = {
  added: [{ key: 'local:mods/sodium.jar', title: 'Sodium', path: 'mods/sodium.jar' }],
  skipped: [],
  removed: [],
};

function setup(pack = FABRIC, handlers: Record<string, Handler> = {}) {
  return editorBackend({
    pack,
    // Um item no pack, para a lista de Mods (com a busca) aparecer.
    inventory: makeInventory([SODIUM_ITEM]),
    handlers: {
      search_projects: () => makePage([]),
      project_details: () => makePreview({ title: 'Sodium', projectId: 'AANobbMI' }),
      project_versions: () => makeVersions(),
      add_local_discard: () => null,
      ...handlers,
    },
  });
}

async function openAdd(url: string) {
  renderApp(`${url}/adicionar`);
  return screen.findByRole('heading', { level: 1, name: 'Adicionar ao pack' }, { timeout: 10_000 });
}

async function chooseFile() {
  await userEvent.click(screen.getByRole('button', { name: 'Escolher arquivo do computador…' }));
  return screen.findByRole('list', { name: 'Arquivos para adicionar' }, { timeout: 10_000 });
}

describe('arquivo do computador', () => {
  it('achado pelo hash: oferece a referência ao Modrinth e abre o diálogo de dependências (CA-T08-04); axe', async () => {
    const { url, backend } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => inspected('T1', report({ matches: [SODIUM_MATCH] })),
      add_plan: () => makePlan({ nodes: [makeNode({ projectId: 'AANobbMI', title: 'Sodium' })] }),
    });
    await openAdd(url);
    const list = await chooseFile();
    expect(within(list).getByText('Este arquivo é o Sodium 0.6.0 do Modrinth.')).toBeDefined();
    expect(
      within(list).getByText(/1,2 MB · Sodium 0\.6\.0 · Para Fabric · Minecraft 1\.21\.1/),
    ).toBeDefined();
    expect(backend.callsOf('add_local_inspect')[0]?.args).toMatchObject({ tokens: ['T1'] });
    expect(await axePage(document.body)).toHaveNoViolations();

    await userEvent.click(
      within(list).getByRole('button', {
        name: 'Adicionar como referência ao Modrinth (recomendado)',
      }),
    );
    expect(
      await screen.findByRole('dialog', { name: /^Adicionar (Sodium|1 item ao pack)$/ }),
    ).toBeDefined();
    expect(backend.callsOf('add_plan')[0]?.args.request).toEqual({
      items: [{ source: 'modrinth', projectId: 'AANobbMI', versionId: 'SMxNOGZ6' }],
    });
    // A referência não copia o jar: nenhum `add_local_apply`.
    expect(backend.callsOf('add_local_apply')).toHaveLength(0);
  });

  it('achado: também pode entrar como arquivo local', async () => {
    const { url, backend } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => inspected('T1', report({ matches: [SODIUM_MATCH] })),
      add_local_apply: () => ADDED,
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(
      within(list).getByRole('button', { name: 'Adicionar como arquivo local' }),
    );
    expect(await within(list).findByText('Adicionado ao pack (mods/sodium.jar).')).toBeDefined();
    expect(backend.callsOf('add_local_apply')[0]?.args.items).toEqual([
      {
        token: 'T1',
        sha256: 'a'.repeat(64),
        kind: 'mod',
        side: 'client',
        acceptIncompatible: false,
      },
    ]);
    expect(screen.getByRole('link', { name: 'Voltar para Mods · 1 adicionado' })).toBeDefined();
  });

  it('o arquivo aparece como adicionado quando a gravação termina, sem esperar as releituras', async () => {
    const inventory = makeInventory([SODIUM_ITEM]);
    const slow = deferred<Inventory>();
    let saved = false;
    let rereads = 0;
    const { url } = setup(FABRIC, {
      inventory_list: () => {
        if (!saved) return inventory;
        rereads += 1;
        return slow.promise;
      },
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => inspected('T1', report({ matches: [SODIUM_MATCH] })),
      add_local_apply: () => {
        saved = true;
        return ADDED;
      },
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(
      within(list).getByRole('button', { name: 'Adicionar como arquivo local' }),
    );
    await waitFor(() => {
      expect(rereads).toBeGreaterThan(0);
    });
    expect(await within(list).findByText('Adicionado ao pack (mods/sodium.jar).')).toBeDefined();
    slow.resolve(inventory);
  });

  /** Dois arquivos na lista, cada um com a gravação que o teste termina quando quer. */
  async function twoFiles() {
    const writes = {
      T1: deferred<AddResult | AppError>(),
      T2: deferred<AddResult | AppError>(),
    };
    const { url, backend } = setup(FABRIC, {
      add_local_choose_files: () => [
        { token: 'T1', fileName: 'um.jar' },
        { token: 'T2', fileName: 'dois.jar' },
      ],
      add_local_inspect: () => [
        ...inspected('T1', report({ fileName: 'um.jar' })),
        ...inspected('T2', report({ fileName: 'dois.jar' })),
      ],
      add_local_apply: async (args) => {
        const [item] = args.items as { token: 'T1' | 'T2' }[];
        if (!item) throw new Error('add_local_apply sem arquivo');
        const outcome = await writes[item.token].promise;
        return 'code' in outcome ? ipcError(outcome) : outcome;
      },
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar um.jar' }));
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar dois.jar' }));
    await waitFor(() => {
      expect(backend.callsOf('add_local_apply')).toHaveLength(2);
    });
    return { writes, list, backend };
  }

  function addedFile(name: string): AddResult {
    return {
      added: [{ key: `local:mods/${name}`, title: name, path: `mods/${name}` }],
      skipped: [],
      removed: [],
    };
  }

  const cardOf = (list: HTMLElement, name: string) => within(list).getByRole('listitem', { name });

  it('dois arquivos seguidos: cada cartão mostra a própria gravação e o próprio resultado', async () => {
    const { writes, list } = await twoFiles();
    for (const name of ['um.jar', 'dois.jar']) {
      const button = within(cardOf(list, name)).getByRole('button', { name: `Adicionar ${name}` });
      expect(button.getAttribute('aria-busy')).toBe('true');
    }
    writes.T1.resolve(addedFile('um.jar'));
    expect(await within(list).findByText('Adicionado ao pack (mods/um.jar).')).toBeDefined();
    expect(
      within(cardOf(list, 'dois.jar'))
        .getByRole('button', { name: 'Adicionar dois.jar' })
        .getAttribute('aria-busy'),
    ).toBe('true');
    writes.T2.resolve(addedFile('dois.jar'));
    expect(await within(list).findByText('Adicionado ao pack (mods/dois.jar).')).toBeDefined();
    expect(screen.getByRole('link', { name: 'Voltar para Mods · 2 adicionados' })).toBeDefined();
  });

  it('dois arquivos seguidos: a falha do primeiro aparece no cartão dele', async () => {
    const { writes, list } = await twoFiles();
    writes.T1.resolve(
      makeAppError(
        { domain: 'project', code: 'INVALID_INPUT' },
        { params: { field: 'file', reason: 'changed', name: 'um.jar' } },
      ),
    );
    writes.T2.resolve(addedFile('dois.jar'));
    expect(
      await within(cardOf(list, 'um.jar')).findByText(
        'O arquivo um.jar mudou depois de lido. Escolha o arquivo de novo.',
      ),
    ).toBeDefined();
    expect(
      await within(cardOf(list, 'dois.jar')).findByText('Adicionado ao pack (mods/dois.jar).'),
    ).toBeDefined();
  });

  it('sair com uma gravação em andamento: o arquivo só é esquecido quando ela termina', async () => {
    const { writes, backend } = await twoFiles();
    writes.T1.resolve(addedFile('um.jar'));
    await screen.findByText('Adicionado ao pack (mods/um.jar).');
    await userEvent.click(screen.getByRole('button', { name: 'Voltar para a busca' }));
    await waitFor(() => {
      expect(backend.callsOf('add_local_discard')).toHaveLength(1);
    });
    // Esquecer o T2 agora apagaria o download que a gravação de um link direto está lendo.
    expect(backend.callsOf('add_local_discard')[0]?.args).toEqual({ tokens: ['T1'] });
    writes.T2.resolve(addedFile('dois.jar'));
    expect(
      await screen.findByRole('link', { name: 'Voltar para Mods · 2 adicionados' }),
    ).toBeDefined();
    await waitFor(() => {
      expect(backend.callsOf('add_local_discard').at(-1)?.args).toEqual({ tokens: ['T2'] });
    });
  });

  it('adicionado como referência: o cartão mostra que entrou e não oferece de novo', async () => {
    const { url } = setup(FABRIC, {
      add_local_choose_files: () => [
        { token: 'T1', fileName: 'sodium.jar' },
        { token: 'T2', fileName: 'outro.jar' },
      ],
      add_local_inspect: () => [
        ...inspected('T1', report({ matches: [SODIUM_MATCH] })),
        ...inspected('T2', report({ fileName: 'outro.jar' })),
      ],
      add_plan: () => makePlan({ nodes: [makeNode({ projectId: 'AANobbMI', title: 'Sodium' })] }),
      add_apply: (): AddResult => ({
        added: [{ key: 'modrinth:AANobbMI', title: 'Sodium', path: 'mods/sodium.pw.toml' }],
        skipped: [],
        removed: [],
      }),
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(
      within(list).getByRole('button', {
        name: 'Adicionar como referência ao Modrinth (recomendado)',
      }),
    );
    const dialog = await screen.findByRole('dialog');
    await userEvent.click(await within(dialog).findByRole('button', { name: 'Adicionar 1 item' }));
    expect(
      await within(list).findByText('Adicionado ao pack (mods/sodium.pw.toml).'),
    ).toBeDefined();
    const card = cardOf(list, 'sodium.jar');
    expect(within(card).queryByRole('button', { name: /Adicionar como/ })).toBeNull();
    expect(within(list).getByRole('button', { name: 'Adicionar outro.jar' })).toBeDefined();
  });

  it('voltar para a janela não relê os arquivos: os que entraram já foram esquecidos', async () => {
    let reads = 0;
    const { url } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => {
        reads += 1;
        return inspected('T1', report());
      },
      add_local_apply: () => ADDED,
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar sodium.jar' }));
    await within(list).findByText('Adicionado ao pack (mods/sodium.jar).');
    await act(async () => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
      await Promise.resolve();
    });
    act(() => {
      focusManager.setFocused(undefined);
    });
    expect(reads).toBe(1);
    expect(within(list).getByText('Adicionado ao pack (mods/sodium.jar).')).toBeDefined();
  });

  describe('com a lista de arquivos aberta, a última ação manda', () => {
    async function openWithFiles() {
      const app = setup(FABRIC, {
        discover_categories: () => CATEGORIES,
        search_projects: () => makePage([MODMENU]),
        add_local_inspect: () => inspected('D1', report()),
        add_link_modrinth: (): ModrinthLinkTarget => ({
          projectId: 'AANobbMI',
          title: 'Sodium',
          kind: 'mod',
          versionId: null,
        }),
      });
      await openAdd(app.url);
      await app.backend.emit('local-files-dropped', {
        files: [{ token: 'D1', fileName: 'sodium.jar' }],
        ignored: 0,
      });
      await screen.findByRole('list', { name: 'Arquivos para adicionar' }, { timeout: 10_000 });
      return app;
    }

    async function expectClosed(backend: { callsOf: (command: string) => { args: unknown }[] }) {
      expect(screen.queryByRole('list', { name: 'Arquivos para adicionar' })).toBeNull();
      await waitFor(() => {
        expect(backend.callsOf('add_local_discard').at(-1)?.args).toEqual({ tokens: ['D1'] });
      });
    }

    it('digitar na busca fecha a lista e mostra os resultados', async () => {
      const { backend } = await openWithFiles();
      await userEvent.type(
        screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
        'mod',
      );
      await expectClosed(backend);
      expect(
        await screen.findByRole('rowgroup', { name: /^Resultados para/ }, { timeout: 5000 }),
      ).toBeDefined();
    });

    it('colar um link fecha a lista e lê o link', async () => {
      const { backend } = await openWithFiles();
      await userEvent.click(
        screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' }),
      );
      await userEvent.paste('https://modrinth.com/mod/sodium');
      await expectClosed(backend);
      expect(
        await screen.findByRole('button', { name: 'Ver Sodium' }, { timeout: 10_000 }),
      ).toBeDefined();
    });

    it('trocar o tipo fecha a lista', async () => {
      const { backend } = await openWithFiles();
      await userEvent.click(screen.getByRole('radio', { name: 'Shaders' }));
      await expectClosed(backend);
    });

    it('mexer num filtro fecha a lista', async () => {
      const { backend } = await openWithFiles();
      await userEvent.click(await screen.findByRole('button', { name: 'Magia' }));
      await expectClosed(backend);
      await waitFor(() => {
        expect(backend.callsOf('search_projects').at(-1)?.args.request).toMatchObject({
          category: 'magia',
        });
      });
    });
  });

  it('jar Fabric num pack Forge: bloqueio com a explicação e "Adicionar mesmo assim" (CA-T08-05); axe', async () => {
    const { url, backend } = setup(FORGE, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () =>
        inspected(
          'T1',
          report({ incompatible: [{ kind: 'loader', found: ['fabric'], pack: 'forge' }] }),
        ),
      add_local_apply: () => ADDED,
    });
    await openAdd(url);
    const list = await chooseFile();
    const block = within(list).getByRole('alert');
    expect(within(block).getByText('Este arquivo não serve para este pack.')).toBeDefined();
    expect(
      within(block).getByText('Ele é um mod para Fabric, e este pack usa Forge.'),
    ).toBeDefined();
    expect(within(block).getByText(/o arquivo aparece como problema no diagnóstico/)).toBeDefined();
    expect(within(list).queryByRole('button', { name: /Adicionar sodium\.jar/ })).toBeNull();
    expect(await axePage(document.body)).toHaveNoViolations();

    await userEvent.click(within(block).getByRole('button', { name: 'Adicionar mesmo assim' }));
    expect(await within(list).findByText('Adicionado ao pack (mods/sodium.jar).')).toBeDefined();
    expect(backend.callsOf('add_local_apply')[0]?.args.items).toEqual([
      {
        token: 'T1',
        sha256: 'a'.repeat(64),
        kind: 'mod',
        side: 'client',
        acceptIncompatible: true,
      },
    ]);
  });

  it('versão do Minecraft incompatível e tipo que o usuário escolhe', async () => {
    const { url, backend } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'pacote.zip' }],
      add_local_inspect: () =>
        inspected(
          'T1',
          report({
            fileName: 'pacote.zip',
            kind: null,
            modInfo: null,
            incompatible: [],
            sideNote: 'unknown',
          }),
        ),
      add_local_apply: () => ADDED,
    });
    await openAdd(url);
    const list = await chooseFile();
    const select = within(list).getByRole('combobox', { name: 'Tipo' });
    await userEvent.selectOptions(select, 'Resource pack');
    expect(within(list).getByText(/copiado para a pasta resourcepacks do pack/)).toBeDefined();
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar pacote.zip' }));
    await waitFor(() => {
      expect(backend.callsOf('add_local_apply')[0]?.args.items).toMatchObject([
        { kind: 'resourcePack' },
      ]);
    });
  });

  it('o erro da gravação aparece no cartão, com a frase do motivo', async () => {
    const { url } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => inspected('T1', report()),
      add_local_apply: () =>
        ipcError(
          makeAppError(
            { domain: 'project', code: 'INVALID_INPUT' },
            { params: { field: 'file', reason: 'changed', name: 'sodium.jar' } },
          ),
        ),
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar sodium.jar' }));
    expect(
      await within(list).findByText(
        'O arquivo sodium.jar mudou depois de lido. Escolha o arquivo de novo.',
      ),
    ).toBeDefined();
  });

  it('arquivo que o .packwizignore exclui: o cartão diz a regra culpada e como resolver', async () => {
    const { url } = setup(FABRIC, {
      add_local_choose_files: () => [{ token: 'T1', fileName: 'sodium.jar' }],
      add_local_inspect: () => inspected('T1', report()),
      add_local_apply: () =>
        ipcError(
          makeAppError(
            { domain: 'project', code: 'INVALID_INPUT' },
            { params: { field: 'file', reason: 'ignored', name: 'sodium.jar', rule: '*.jar' } },
          ),
        ),
    });
    await openAdd(url);
    const list = await chooseFile();
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar sodium.jar' }));
    expect(
      await within(list).findByText(
        'A regra “*.jar” do .packwizignore não deixa sodium.jar entrar no pack. Apague ou mude essa regra no arquivo .packwizignore, na pasta do pack, e tente de novo.',
      ),
    ).toBeDefined();
  });

  it('já no pack, e o diálogo cancelado não abre nada', async () => {
    let picked = [{ token: 'T1', fileName: 'sodium.jar' }];
    const { url, backend } = setup(FABRIC, {
      add_local_choose_files: () => picked,
      add_local_inspect: () =>
        inspected(
          'T1',
          report({ inPack: { path: 'mods/sodium.jar', name: 'Sodium', sameFile: true } }),
        ),
    });
    await openAdd(url);
    const list = await chooseFile();
    expect(within(list).getByText('Este arquivo já está no pack (Sodium).')).toBeDefined();
    await userEvent.click(screen.getByRole('button', { name: 'Voltar para a busca' }));
    expect(screen.queryByRole('list', { name: 'Arquivos para adicionar' })).toBeNull();
    // Voltar esquece o arquivo no backend.
    await waitFor(() => {
      expect(backend.callsOf('add_local_discard').at(-1)?.args).toEqual({ tokens: ['T1'] });
    });
    picked = [];
    await userEvent.click(screen.getByRole('button', { name: 'Escolher arquivo do computador…' }));
    await waitFor(() => {
      expect(backend.callsOf('add_local_choose_files')).toHaveLength(2);
    });
    expect(screen.queryByRole('list', { name: 'Arquivos para adicionar' })).toBeNull();
  });

  it('arquivos soltos na página abrem a lista; os outros tipos ficam de fora com aviso', async () => {
    const { url, backend } = setup(FABRIC, {
      add_local_inspect: () => inspected('D1', report()),
    });
    await openAdd(url);
    await backend.emit('local-files-dropped', {
      files: [{ token: 'D1', fileName: 'sodium.jar' }],
      ignored: 2,
    });
    expect(
      await screen.findByRole('list', { name: 'Arquivos para adicionar' }, { timeout: 10_000 }),
    ).toBeDefined();
    expect(screen.getByText('2 itens não são .jar nem .zip e ficaram de fora.')).toBeDefined();
  });

  it('arquivos soltos na lista de Mods abrem a página Adicionar com eles', async () => {
    const { url, backend } = setup(FABRIC, {
      add_local_inspect: () => inspected('D1', report()),
    });
    renderApp(`${url}/mods`);
    await screen.findByRole('searchbox', { name: 'Buscar no pack' }, { timeout: 10_000 });
    await backend.emit('local-files-dropped', {
      files: [{ token: 'D1', fileName: 'sodium.jar' }],
      ignored: 0,
    });
    expect(
      await screen.findByRole(
        'heading',
        { level: 1, name: 'Adicionar ao pack' },
        { timeout: 10_000 },
      ),
    ).toBeDefined();
    expect(
      await screen.findByRole('list', { name: 'Arquivos para adicionar' }, { timeout: 10_000 }),
    ).toBeDefined();
    expect(backend.callsOf('add_local_inspect')[0]?.args).toMatchObject({ tokens: ['D1'] });
  });
});

describe('links colados no campo único', () => {
  async function paste(text: string) {
    const input = screen.getByRole('searchbox', { name: 'Buscar pelo nome ou colar um link' });
    await userEvent.clear(input);
    await userEvent.click(input);
    await userEvent.paste(text);
  }

  it('http:// é recusado sem nenhum comando (CA-T08-07); axe', async () => {
    const { url, backend } = setup();
    await openAdd(url);
    await paste('http://example.com/mods/sodium.jar');
    expect(await screen.findByText('Links http:// não são aceitos.')).toBeDefined();
    expect(screen.getByText(/Nada foi baixado/)).toBeDefined();
    expect(await axePage(document.body)).toHaveNoViolations();
    const linkCommands = backend.calls.filter((call) =>
      /^(add_link|curseforge_link|add_local)/.test(call.command),
    );
    expect(linkCommands).toEqual([]);
  });

  it('link desconhecido diz quais links funcionam', async () => {
    const { url } = setup();
    await openAdd(url);
    await paste('https://example.com/pagina.html');
    expect(await screen.findByText('O Warden não sabe adicionar este link.')).toBeDefined();
  });

  it('link de projeto do Modrinth abre a pré-visualização', async () => {
    const target: ModrinthLinkTarget = {
      projectId: 'AANobbMI',
      title: 'Sodium',
      kind: 'mod',
      versionId: null,
    };
    const { url, backend } = setup(FABRIC, { add_link_modrinth: () => target });
    await openAdd(url);
    await paste('https://modrinth.com/mod/sodium');
    await waitFor(
      () => {
        expect(backend.callsOf('project_details').at(-1)?.args).toMatchObject({
          source: 'modrinth',
          projectId: 'AANobbMI',
        });
      },
      { timeout: 10_000 },
    );
    expect(backend.callsOf('add_link_modrinth')[0]?.args).toMatchObject({
      url: 'https://modrinth.com/mod/sodium',
    });
    expect(
      backend
        .callsOf('search_projects')
        .every((call) => !JSON.stringify(call.args).includes('modrinth.com')),
    ).toBe(true);
  });

  it('link de projeto do mesmo tipo não mexe nos marcados', async () => {
    const { url, backend } = setup(FABRIC, {
      search_projects: () => makePage([MODMENU, APPLESKIN]),
      add_plan: () => makePlan({ nodes: [makeNode()] }),
      add_link_modrinth: (): ModrinthLinkTarget => ({
        projectId: 'AANobbMI',
        title: 'Sodium',
        kind: 'mod',
        versionId: null,
      }),
    });
    await openAdd(url);
    await paste('mod');
    await userEvent.click(
      await screen.findByRole(
        'checkbox',
        { name: 'Marcar AppleSkin para adicionar' },
        { timeout: 5000 },
      ),
    );
    await paste('https://modrinth.com/mod/sodium');
    await waitFor(
      () => {
        expect(backend.callsOf('project_details')).not.toHaveLength(0);
      },
      { timeout: 10_000 },
    );
    expect(screen.getByRole('region', { name: 'Itens marcados' }).textContent).toContain(
      '1 marcado · AppleSkin',
    );
  });

  it('link de outro tipo volta os filtros ao começo: a busca seguinte não leva a categoria', async () => {
    const { url, backend } = setup(FABRIC, {
      discover_categories: () => CATEGORIES,
      add_link_modrinth: (): ModrinthLinkTarget => ({
        projectId: 'R6NEzAwj',
        title: 'Complementary',
        kind: 'shader',
        versionId: null,
      }),
    });
    await openAdd(url);
    await userEvent.click(await screen.findByRole('button', { name: 'Magia' }));
    await paste('https://modrinth.com/shader/complementary-reimagined');
    // O projeto do link abre no detalhe (a troca de tipo não o fecha).
    await waitFor(
      () => {
        expect(backend.callsOf('project_details').at(-1)?.args).toMatchObject({
          projectId: 'R6NEzAwj',
        });
      },
      { timeout: 10_000 },
    );
    await paste('luz');
    await waitFor(
      () => {
        expect(backend.callsOf('search_projects').at(-1)?.args.request).toMatchObject({
          query: 'luz',
          kind: 'shader',
          category: null,
        });
      },
      { timeout: 5000 },
    );
  });

  it('arquivos soltos fecham a pré-visualização aberta', async () => {
    const target: ModrinthLinkTarget = {
      projectId: 'AANobbMI',
      title: 'Sodium',
      kind: 'mod',
      versionId: null,
    };
    const { url, backend } = setup(FABRIC, {
      add_link_modrinth: () => target,
      add_local_inspect: () => inspected('D1', report()),
    });
    await openAdd(url);
    await paste('https://modrinth.com/mod/sodium');
    await waitFor(
      () => {
        expect(backend.callsOf('project_details')).not.toHaveLength(0);
      },
      { timeout: 10_000 },
    );
    // O detalhe ocupa o lugar dos filtros.
    expect(screen.queryByRole('complementary', { name: 'Filtros' })).toBeNull();
    await backend.emit('local-files-dropped', {
      files: [{ token: 'D1', fileName: 'sodium.jar' }],
      ignored: 0,
    });
    expect(
      await screen.findByRole('list', { name: 'Arquivos para adicionar' }, { timeout: 10_000 }),
    ).toBeDefined();
    expect(screen.getByRole('complementary', { name: 'Filtros' })).toBeDefined();
  });

  it('link de versão do Modrinth abre o diálogo com aquela versão', async () => {
    const target: ModrinthLinkTarget = {
      projectId: 'AANobbMI',
      title: 'Sodium',
      kind: 'mod',
      versionId: 'SMxNOGZ6',
    };
    const { url, backend } = setup(FABRIC, {
      add_link_modrinth: () => target,
      add_plan: () => makePlan({ nodes: [makeNode({ projectId: 'AANobbMI', title: 'Sodium' })] }),
    });
    await openAdd(url);
    await paste('https://modrinth.com/mod/sodium/version/mc1.21.1-0.6.0-fabric');
    expect(
      await screen.findByRole(
        'dialog',
        { name: /^Adicionar (Sodium|1 item ao pack)$/ },
        { timeout: 10_000 },
      ),
    ).toBeDefined();
    expect(backend.callsOf('add_plan')[0]?.args.request).toEqual({
      items: [{ source: 'modrinth', projectId: 'AANobbMI', versionId: 'SMxNOGZ6' }],
    });
  });

  it('link direto: baixa, lê e grava pelo link', async () => {
    const { url, backend } = setup(FORGE, {
      add_link_download: () => ({ token: 'L1', fileName: 'Meu Mod.jar' }),
      add_local_inspect: () =>
        inspected(
          'L1',
          report({
            fileName: 'Meu Mod.jar',
            modInfo: {
              id: 'meumod',
              name: 'Meu Mod',
              version: '1.0',
              loaders: ['forge'],
              minecraft: null,
            },
            side: 'both',
            sideNote: 'unknown',
          }),
        ),
      add_local_apply: () => ({
        added: [
          { key: 'url:mods/meu-mod.pw.toml', title: 'Meu Mod', path: 'mods/meu-mod.pw.toml' },
        ],
        skipped: [],
        removed: [],
      }),
    });
    await openAdd(url);
    await paste('https://files.example.com/mods/Meu%20Mod.jar');
    const list = await screen.findByRole(
      'list',
      { name: 'Arquivos para adicionar' },
      { timeout: 10_000 },
    );
    expect(within(list).getByText(/Baixado de files\.example\.com/)).toBeDefined();
    expect(within(list).getByText('Lado desconhecido — confira se é só de cliente.')).toBeDefined();
    expect(backend.callsOf('add_link_download')[0]?.args).toMatchObject({
      url: 'https://files.example.com/mods/Meu%20Mod.jar',
    });
    await userEvent.click(within(list).getByRole('button', { name: 'Adicionar pelo link' }));
    expect(
      await within(list).findByText('Adicionado ao pack (mods/meu-mod.pw.toml).'),
    ).toBeDefined();
  });

  it('link direto com nome de arquivo já usado: avisa e não oferece adicionar', async () => {
    const { url } = setup(FORGE, {
      add_link_download: () => ({ token: 'L1', fileName: 'meumod.jar' }),
      add_local_inspect: () =>
        inspected(
          'L1',
          report({
            fileName: 'meumod.jar',
            inPack: { path: 'mods/meumod.pw.toml', name: 'Meu Mod', sameFile: false },
          }),
        ),
    });
    await openAdd(url);
    await paste('https://files.example.com/meumod.jar');
    const list = await screen.findByRole(
      'list',
      { name: 'Arquivos para adicionar' },
      { timeout: 10_000 },
    );
    expect(
      within(list).getByText(
        'Já existe no pack um arquivo com este nome (mods/meumod.pw.toml). Para usar o do link, remova o outro antes.',
      ),
    ).toBeDefined();
    expect(within(list).queryByRole('button', { name: 'Adicionar pelo link' })).toBeNull();
  });

  it('link direto com erro mostra o motivo e baixa de novo', async () => {
    let attempts = 0;
    const { url, backend } = setup(FABRIC, {
      add_link_download: () => {
        attempts += 1;
        return ipcError(makeAppError({ domain: 'http', code: 'NOT_FOUND' }));
      },
    });
    await openAdd(url);
    await paste('https://files.example.com/sumiu.jar');
    expect(
      await screen.findByText('Não foi possível baixar este link.', {}, { timeout: 10_000 }),
    ).toBeDefined();
    await userEvent.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    await waitFor(() => {
      expect(attempts).toBe(2);
    });
    expect(backend.callsOf('add_local_inspect')).toHaveLength(0);
  });
});
