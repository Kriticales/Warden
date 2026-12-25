import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type { ImportedPack, ImportPreview } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { ipcError, mockBackend, type Handler } from '../../../test/backend';
import {
  makeAppError,
  makeHygieneFinding,
  makeImportPreview,
  makePackRow,
} from '../../../test/factories';
import { renderApp } from '../../../test/render';

const FOLDER = 'D:/Packs/meu-pack-antigo';
const PACK_ID = '01JA0000000000000000000077';

function imported(overrides: Partial<ImportedPack> = {}): ImportedPack {
  return {
    id: PACK_ID,
    path: FOLDER,
    copiedIdReplaced: false,
    relocated: false,
    requiredIgnoreAdded: [],
    readOnlyReason: null,
    ...overrides,
  };
}

/** Os três itens do CA-T04-01. */
const DIRTY = [
  makeHygieneFinding({ path: 'config/x.toml.bak', bytes: 4096 }),
  makeHygieneFinding({
    path: 'packwiz-installer-bootstrap.jar',
    bytes: 59392,
    reasons: [{ kind: 'pattern', pattern: '/packwiz-installer*.jar', group: 'serverOnly' }],
  }),
  makeHygieneFinding({
    path: '.packwiz.toml',
    bytes: 512,
    reasons: [{ kind: 'pattern', pattern: '/.packwiz.toml', group: 'serverOnly' }],
  }),
];

/** A Lixeira do sistema recusou um item da limpeza. */
function trashFailed(path: string): never {
  return ipcError(makeAppError({ domain: 'project', code: 'TRASH_FAILED' }, { params: { path } }));
}

function openBackend(preview: ImportPreview | Handler, extra: Record<string, Handler> = {}) {
  return mockBackend({
    pack_import_preview: typeof preview === 'function' ? preview : () => preview,
    pack_import: () => imported(),
    pack_hygiene_fix: ({ paths }) => paths,
    pack_get: () => makePackRow({ id: PACK_ID, name: 'Meu pack antigo', path: FOLDER }),
    pack_hygiene_scan: () => [],
    ...extra,
  });
}

/** Meus packs com o diálogo Abrir pack da pasta escolhida (D38). */
function renderOpen() {
  return renderApp(`/packs?pasta=${encodeURIComponent(FOLDER)}`);
}

const WRITES = ['pack_import', 'pack_hygiene_fix', 'pack_create', 'pack_relocate'];

describe('Abrir pack (T04), em diálogo sobre Meus packs', () => {
  it('mostra o pack, o loader suportado e a higiene com tamanho e motivo; passa no axe', async () => {
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY }));
    renderOpen();
    expect(await screen.findByText('Meu pack antigo', {}, { timeout: 5000 })).toBeDefined();
    expect(screen.getByText(`Pasta packwiz em ${FOLDER}`)).toBeDefined();
    expect(screen.getByText('Minecraft 1.20.1 · NeoForge')).toBeDefined();
    expect(screen.getByText('suportado')).toBeDefined();
    const panel = screen.getByRole('region', {
      name: '3 arquivos não deveriam ir para quem joga o pack',
    });
    const rows = within(panel).getAllByRole('row').slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      'config/x.toml.bakvai para os jogadores4,0 KBcópia de segurança',
      'packwiz-installer-bootstrap.jarvai para os jogadores58,0 KBferramenta, não conteúdo',
      '.packwiz.tomlvai para os jogadores512 Barquivo de outro programa',
    ]);
    for (const row of rows) {
      expect(within(row).getByRole<HTMLInputElement>('checkbox').checked).toBe(true);
    }
    expect(backend.callsOf('pack_import_preview')[0]?.args).toEqual({ path: FOLDER });
    // Verificar não escreve nada.
    expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([]);
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('CA-T04-01 (interface): "Limpar" registra o pack e limpa os três marcados', async () => {
    const user = userEvent.setup();
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY }));
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Limpar 3 arquivos e abrir' }));
    expect(
      await screen.findByText(
        '3 arquivos limpos. Para recuperar, veja os pontos de segurança no Histórico ou a Lixeira do sistema.',
      ),
    ).toBeDefined();
    expect(await screen.findByRole('heading', { level: 1, name: 'Meu pack antigo' })).toBeDefined();
    expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([
      { command: 'pack_import', args: { path: FOLDER, addControls: true } },
      {
        command: 'pack_hygiene_fix',
        args: {
          packId: PACK_ID,
          paths: ['config/x.toml.bak', 'packwiz-installer-bootstrap.jar', '.packwiz.toml'],
        },
      },
    ]);
  });

  it('desmarcar um item tira ele da limpeza', async () => {
    const user = userEvent.setup();
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY }));
    renderOpen();
    await user.click(await screen.findByRole('checkbox', { name: 'Limpar .packwiz.toml' }));
    await user.click(screen.getByRole('button', { name: 'Limpar 2 arquivos e abrir' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix')[0]?.args.paths).toEqual([
        'config/x.toml.bak',
        'packwiz-installer-bootstrap.jar',
      ]);
    });
  });

  it('CA-T04-07: mundos e capturas de tela vêm desmarcados, com a explicação', async () => {
    const user = userEvent.setup();
    const backend = openBackend(
      makeImportPreview({
        hygiene: [
          makeHygieneFinding({ path: 'config/x.toml.bak' }),
          makeHygieneFinding({ path: 'saves', isDir: true, inIndex: false }),
          makeHygieneFinding({ path: 'screenshots', isDir: true }),
        ],
      }),
    );
    renderOpen();
    const clean = await screen.findByRole('button', { name: 'Limpar 1 arquivo e abrir' });
    for (const path of ['saves', 'screenshots']) {
      const box = screen.getByRole<HTMLInputElement>('checkbox', { name: `Limpar ${path}` });
      expect(box.checked).toBe(false);
    }
    expect(
      screen.getByText(
        'Mundos (saves) e capturas de tela (screenshots) vêm desmarcados, porque são arquivos seus. Marque se quiser limpar também.',
      ),
    ).toBeDefined();
    await user.click(clean);
    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
        ['config/x.toml.bak'],
      ]);
    });
  });

  it('CA-T04-07: só com mundos na lista, Limpar fica desligado e “Agora não” abre o pack', async () => {
    const user = userEvent.setup();
    const backend = openBackend(
      makeImportPreview({ hygiene: [makeHygieneFinding({ path: 'saves', isDir: true })] }),
    );
    renderOpen();
    const later = await screen.findByRole('button', { name: 'Agora não' });
    const button = screen.getByRole<HTMLButtonElement>('button', { name: /^Limpar/ });
    expect(button.textContent).toBe('Limpar');
    expect(button.disabled).toBe(true);
    await user.click(later);
    await waitFor(() => {
      expect(backend.callsOf('pack_import')).toHaveLength(1);
    });
    expect(backend.callsOf('pack_hygiene_fix')).toEqual([]);
  });

  it('CA-T04-04 (interface): "Agora não" só registra o pack, sem limpar', async () => {
    const user = userEvent.setup();
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY }), {
      pack_import: () => imported({ requiredIgnoreAdded: ['/.warden/', '/CHANGELOG.md'] }),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Agora não' }));
    expect(
      await screen.findByText('Linhas acrescentadas ao .packwizignore: /.warden/, /CHANGELOG.md'),
    ).toBeDefined();
    expect(await screen.findByRole('heading', { level: 1, name: 'Meu pack antigo' })).toBeDefined();
    expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([
      { command: 'pack_import', args: { path: FOLDER, addControls: true } },
    ]);
  });

  it('CA-T04-02 (interface): pack Quilt mostra a mensagem e não registra nada', async () => {
    const backend = openBackend(() =>
      ipcError(
        makeAppError(
          { domain: 'project', code: 'UNSUPPORTED_LOADER' },
          { params: { loader: 'quilt' } },
        ),
      ),
    );
    renderOpen();
    expect(
      await screen.findByText('Este pack usa Quilt, que o Warden ainda não suporta.'),
    ).toBeDefined();
    expect(
      screen.getByText(
        'Nada foi alterado na pasta. Packs Forge, NeoForge e Fabric abrem normalmente.',
      ),
    ).toBeDefined();
    expect(screen.getByRole('button', { name: 'Escolher outra pasta' })).toBeDefined();
    expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([]);
    expect(await axePage(document.body)).toHaveNoViolations();
  });

  it('mais de um loader e pasta sem pack.toml têm frases próprias', async () => {
    openBackend(() =>
      ipcError(
        makeAppError(
          { domain: 'project', code: 'UNSUPPORTED_LOADER' },
          { params: { reason: 'multiple' } },
        ),
      ),
    );
    const first = renderOpen();
    expect(
      await screen.findByText('Este pack declara mais de um loader e não pode ser aberto.'),
    ).toBeDefined();
    first.unmount();

    openBackend(() =>
      ipcError(
        makeAppError(
          { domain: 'project', code: 'INVALID_PACK' },
          { detail: 'pack.toml: arquivo não encontrado' },
        ),
      ),
    );
    renderOpen();
    expect(
      await screen.findByText('Esta pasta não tem um pack packwiz que o Warden consiga ler.'),
    ).toBeDefined();
    expect(
      screen.getByText(/use Abrir ou importar… e Escolher arquivo… em Meus packs/),
    ).toBeDefined();
    expect(screen.getByText('pack.toml: arquivo não encontrado')).toBeDefined();
  });

  it('arquivos de controle: mostra a diferença e respeita a escolha de não adicionar', async () => {
    const user = userEvent.setup();
    const backend = openBackend(
      makeImportPreview({
        missingControls: ['.gitattributes'],
        controlDiffs: [
          { path: '.gitattributes', current: null, suggested: '* -text\n' },
          { path: '.packwizignore', current: '*.log\n', suggested: '*.log\n/.warden/\n' },
        ],
      }),
    );
    renderOpen();
    const panel = await screen.findByRole('region', { name: 'Arquivos de controle' });
    expect(within(panel).getByText('falta')).toBeDefined();
    expect(within(panel).getByText('diferente do padrão')).toBeDefined();
    await user.click(within(panel).getByText('.packwizignore', { selector: 'summary span' }));
    expect(await within(panel).findByText('/.warden/')).toBeDefined();
    const toggle = within(panel).getByRole('checkbox', {
      name: 'Adicionar os arquivos de controle do Warden',
    });
    expect((toggle as HTMLInputElement).checked).toBe(true);
    await user.click(toggle);
    await user.click(screen.getByRole('button', { name: 'Abrir pack' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_import')[0]?.args).toEqual({ path: FOLDER, addControls: false });
    });
  });

  it('CA-T04-03 (interface): cópia de um pack registrado avisa do identificador novo', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview(), {
      pack_import: () => imported({ copiedIdReplaced: true }),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Abrir pack' }));
    expect(
      await screen.findByText(
        'Este pack é uma cópia de outro da lista e ganhou um identificador novo. Os dois têm testes separados.',
      ),
    ).toBeDefined();
  });

  it('CA-T04-06 (interface): pasta movida de um pack da lista avisa que é o mesmo pack', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview(), {
      pack_import: () => imported({ relocated: true }),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Abrir pack' }));
    expect(
      await screen.findByText(
        'Este pack já estava na lista e mudou de lugar: a pasta antiga não tem mais este pack. O Warden passou a usar esta pasta. Se este pack era publicado no GitHub, a pasta nova continua ligada ao mesmo repositório.',
      ),
    ).toBeDefined();
    expect(screen.queryByText(/é uma cópia de outro da lista/)).toBeNull();
  });

  it('git em estado só de leitura: avisa, não oferece limpar e abre só para leitura', async () => {
    const user = userEvent.setup();
    const backend = openBackend(
      makeImportPreview({ hygiene: DIRTY, readOnlyReason: 'rebase em andamento' }),
    );
    renderOpen();
    expect(await screen.findByText('Este pack abre só para leitura.')).toBeDefined();
    expect(screen.getByText('rebase em andamento')).toBeDefined();
    expect(screen.queryByRole('button', { name: /Limpar/ })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Abrir só para leitura' }));
    await waitFor(() => {
      expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([
        { command: 'pack_import', args: { path: FOLDER, addControls: false } },
      ]);
    });
  });

  it('pack já registrado: explica e oferece outra pasta', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview(), {
      pack_import: () => ipcError(makeAppError({ domain: 'project', code: 'ALREADY_REGISTERED' })),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Abrir pack' }));
    expect(await screen.findByText('Este pack já está em Meus packs.')).toBeDefined();
  });

  it('limpeza que falha depois de registrar oferece abrir o pack mesmo assim', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview({ hygiene: DIRTY }), {
      pack_hygiene_fix: () =>
        ipcError(makeAppError({ domain: 'project', code: 'PACK_CHANGED_EXTERNALLY' })),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Limpar 3 arquivos e abrir' }));
    expect(await screen.findByText('O pack foi aberto, mas a limpeza não terminou.')).toBeDefined();
    await user.click(screen.getByRole('button', { name: 'Abrir o pack' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Meu pack antigo' })).toBeDefined();
  });

  it('os marcados já tinham saído da pasta: abre com o aviso normal, sem "0 arquivos limpos"', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview({ hygiene: DIRTY }), { pack_hygiene_fix: () => [] });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Limpar 3 arquivos e abrir' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Meu pack antigo' })).toBeDefined();
    expect(screen.queryByText(/^0 arquivos? limpo/)).toBeNull();
    expect(screen.getByText('“Meu pack antigo” está em Meus packs.')).toBeDefined();
  });

  it('a Lixeira recusa um item: Tentar de novo repete a mesma lista, avisa e abre o pack', async () => {
    const user = userEvent.setup();
    let attempts = 0;
    let left = DIRTY;
    const backend = openBackend(() => makeImportPreview({ hygiene: left }), {
      pack_hygiene_fix: () => {
        attempts += 1;
        return attempts === 1 ? trashFailed('config/x.toml.bak') : ['config/x.toml.bak'];
      },
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Limpar 3 arquivos e abrir' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('tente de novo');
    expect(within(alert).getByRole('button', { name: 'Abrir o pack' })).toBeDefined();

    // Volta do programa que segurava o arquivo: a pasta é verificada de novo, sem o que já saiu.
    left = DIRTY.filter((item) => item.path !== 'packwiz-installer-bootstrap.jar');
    act(() => {
      window.dispatchEvent(new Event('visibilitychange'));
    });
    await waitFor(() => {
      expect(
        screen.queryByRole('checkbox', { name: 'Limpar packwiz-installer-bootstrap.jar' }),
      ).toBeNull();
    });
    await user.click(within(alert).getByRole('button', { name: 'Tentar de novo' }));

    // O pack já estava registrado: só a limpeza se repete, com a mesma lista.
    const args = {
      packId: PACK_ID,
      paths: ['config/x.toml.bak', 'packwiz-installer-bootstrap.jar', '.packwiz.toml'],
    };
    await waitFor(() => {
      expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([
        { command: 'pack_import', args: { path: FOLDER, addControls: true } },
        { command: 'pack_hygiene_fix', args },
        { command: 'pack_hygiene_fix', args },
      ]);
    });
    expect(await screen.findByText(/^1 arquivo limpo\./)).toBeDefined();
    expect(await screen.findByRole('heading', { level: 1, name: 'Meu pack antigo' })).toBeDefined();
  });

  it('o que for desmarcado depois da falha fica fora da nova tentativa', async () => {
    const user = userEvent.setup();
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY.slice(0, 2) }), {
      pack_hygiene_fix: () => trashFailed('config/x.toml.bak'),
    });
    renderOpen();
    await user.click(await screen.findByRole('button', { name: 'Limpar 2 arquivos e abrir' }));
    await screen.findByRole('alert');
    await user.click(screen.getByRole('checkbox', { name: 'Limpar config/x.toml.bak' }));
    await user.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
        ['config/x.toml.bak', 'packwiz-installer-bootstrap.jar'],
        ['packwiz-installer-bootstrap.jar'],
      ]);
    });

    // Sem nada marcado não há o que repetir; abrir o pack continua valendo.
    await screen.findByRole('alert');
    await user.click(
      screen.getByRole('checkbox', { name: 'Limpar packwiz-installer-bootstrap.jar' }),
    );
    expect(screen.queryByRole('button', { name: 'Tentar de novo' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Abrir o pack' })).toBeDefined();
  });

  it('abre como diálogo por cima de Meus packs; Cancelar fecha sem escrever nada', async () => {
    const user = userEvent.setup();
    const backend = openBackend(makeImportPreview({ hygiene: DIRTY }));
    renderOpen();
    const dialog = await screen.findByRole('dialog', { name: 'Abrir pack' });
    // Meus packs continua embaixo.
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Meus packs', hidden: true }),
    ).toBeDefined();
    await within(dialog).findByText('Meu pack antigo');
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(screen.getByRole('heading', { level: 1, name: 'Meus packs' })).toBeDefined();
    expect(backend.calls.filter((call) => WRITES.includes(call.command))).toEqual([]);
  });

  it('Esc fecha o diálogo', async () => {
    const user = userEvent.setup();
    openBackend(makeImportPreview());
    renderOpen();
    await screen.findByRole('dialog', { name: 'Abrir pack' });
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });
});
