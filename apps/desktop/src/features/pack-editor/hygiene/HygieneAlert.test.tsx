/**
 * Limpeza da higiene pelo aviso do cabeçalho: a escolha da pessoa sobrevive às releituras da
 * pasta, o diálogo fecha com aviso depois de limpar e uma falha diz o que ficou e deixa repetir.
 */
import { useQueryClient } from '@tanstack/react-query';
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type { HygieneFinding, Inventory } from '../../../lib/ipc/bindings';
import { usePackChangedInvalidation } from '../../../lib/ipc/events';
import { deferred, ipcError, mockBackend, type Handler } from '../../../test/backend';
import { makeAppError, makeHygieneFinding, makePackRow } from '../../../test/factories';
import { renderWithProviders } from '../../../test/render';
import { useInventory } from '../api';
import { makeInventory } from '../editor.fixtures';
import { usePackWatch } from '../watch';
import { HygieneAlert } from './HygieneAlert';

const BACKUP = makeHygieneFinding({ path: 'config/create.toml.bak' });
const SHOTS = makeHygieneFinding({
  path: 'screenshots',
  isDir: true,
  inIndex: false,
  reasons: [{ kind: 'pattern', pattern: '/screenshots/', group: 'runtime' }],
});
const LOGS = makeHygieneFinding({ path: 'logs', isDir: true, inIndex: false });

const trashFailed = (path: string) =>
  makeAppError(
    { domain: 'project', code: 'TRASH_FAILED' },
    { params: { path }, detail: `${path}: arquivo em uso` },
  );

/** O aviso com o que a tela do pack liga em volta: o vigia, a invalidação e a lista de Mods. */
function renderAlert(initial: HygieneFinding[], handlers: Record<string, Handler> = {}) {
  const pack = makePackRow({ unsavedFiles: 0 });
  /** O que está na pasta agora: o teste troca para simular o disco. */
  const disk = { items: initial };
  const backend = mockBackend({
    pack_hygiene_scan: () => disk.items,
    inventory_list: () => makeInventory(),
    ...handlers,
  });
  function PackScreen() {
    usePackChangedInvalidation(useQueryClient());
    usePackWatch(pack.id);
    useInventory(pack.id);
    return <HygieneAlert packId={pack.id} pack={pack} />;
  }
  renderWithProviders(<PackScreen />);
  /** Outro programa mexe na pasta: o vigia avisa e a higiene é relida. */
  const changeOutside = async (items: HygieneFinding[]) => {
    disk.items = items;
    const before = backend.callsOf('pack_hygiene_scan').length;
    // O ouvinte do evento liga sem esperar; repete até ele estar ouvindo.
    await waitFor(async () => {
      await act(() =>
        backend.emit('pack-changed', { packId: pack.id, areas: ['configs'], external: true }),
      );
      expect(backend.callsOf('pack_hygiene_scan').length).toBeGreaterThan(before);
    });
  };
  return { backend, disk, changeOutside };
}

async function openDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('button', { name: /não devem? ir para os jogadores/ }));
  return screen.findByRole('dialog');
}

const checkbox = (path: string) =>
  screen.getByRole<HTMLInputElement>('checkbox', { name: `Limpar ${path}` });

const closed = () =>
  waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });

describe('limpeza da higiene pelo cabeçalho', () => {
  it('uma releitura com o diálogo aberto não remarca o que a pessoa desmarcou', async () => {
    const user = userEvent.setup();
    const { backend, changeOutside } = renderAlert([BACKUP, SHOTS], {
      pack_hygiene_fix: () => [BACKUP.path],
    });
    await openDialog(user);
    await user.click(checkbox('screenshots'));

    // A pasta mudou por fora: a releitura traz um item novo, que entra marcado (T04).
    await changeOutside([BACKUP, LOGS, SHOTS]);
    await screen.findByRole('checkbox', { name: 'Limpar logs' });

    expect(checkbox('screenshots').checked).toBe(false);
    expect(checkbox('logs').checked).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Limpar 2 arquivos' }));
    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
        [BACKUP.path, 'logs'],
      ]);
    });
  });

  it('fecha e avisa mesmo quando a higiene é relida antes do resto do pack', async () => {
    const user = userEvent.setup();
    const slow = deferred<Inventory>();
    let cleaned = false;
    const { backend, disk } = renderAlert([BACKUP, SHOTS], {
      inventory_list: () => (cleaned ? slow.promise : makeInventory()),
      pack_hygiene_fix: () => {
        cleaned = true;
        disk.items = [SHOTS];
        return [BACKUP.path];
      },
    });
    await openDialog(user);
    await user.click(checkbox('screenshots'));
    await user.click(screen.getByRole('button', { name: 'Limpar 1 arquivo' }));

    await waitFor(() => {
      expect(screen.queryByRole('checkbox', { name: `Limpar ${BACKUP.path}` })).toBeNull();
    });
    // Ainda relendo: o que ela quis manter não volta marcado nem fica a um clique de sair.
    expect(checkbox('screenshots').checked).toBe(false);
    act(() => {
      slow.resolve(makeInventory());
    });

    await closed();
    expect(await screen.findByText(/^1 arquivo limpo\./)).toBeDefined();
    expect(backend.callsOf('pack_hygiene_fix')).toHaveLength(1);
  });

  it('depois de limpar tudo, um item novo só traz o aviso, sem abrir o diálogo', async () => {
    const user = userEvent.setup();
    const { disk, changeOutside } = renderAlert([BACKUP], {
      pack_hygiene_fix: () => {
        disk.items = [];
        return [BACKUP.path];
      },
    });
    await openDialog(user);
    await user.click(screen.getByRole('button', { name: 'Limpar 1 arquivo' }));
    await closed();
    expect(await screen.findByText(/^1 arquivo limpo\./)).toBeDefined();

    await changeOutside([LOGS]);
    await screen.findByRole('button', { name: '1 arquivo que não deve ir para os jogadores' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('a lista que se esvazia por fora fecha o diálogo de vez', async () => {
    const user = userEvent.setup();
    const { changeOutside } = renderAlert([BACKUP]);
    await openDialog(user);
    await changeOutside([]);
    await closed();

    await changeOutside([LOGS]);
    await screen.findByRole('button', { name: '1 arquivo que não deve ir para os jogadores' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('a Lixeira recusa um item (project.TRASH_FAILED)', () => {
  it('diz o que ficou e repete a mesma lista, sem o que a pessoa desmarcou', async () => {
    const user = userEvent.setup();
    let attempts = 0;
    const { backend, disk } = renderAlert([BACKUP, LOGS, SHOTS], {
      pack_hygiene_fix: () => {
        attempts += 1;
        if (attempts === 1) {
          disk.items = [LOGS, SHOTS];
          ipcError(trashFailed('logs'));
        }
        disk.items = [SHOTS];
        return ['logs'];
      },
    });
    const dialog = await openDialog(user);
    await user.click(checkbox('screenshots'));
    await user.click(screen.getByRole('button', { name: 'Limpar 2 arquivos' }));

    const alert = await within(dialog).findByRole('alert');
    expect(alert.textContent).toContain('Não foi possível mandar logs para a Lixeira.');
    expect(alert.textContent).toContain('continua na pasta do pack');
    // A tabela e o botão mostram só o que falta.
    expect(screen.queryByRole('checkbox', { name: `Limpar ${BACKUP.path}` })).toBeNull();
    expect(checkbox('logs').checked).toBe(true);
    expect(checkbox('screenshots').checked).toBe(false);
    expect(screen.getByRole('button', { name: 'Limpar 1 arquivo' })).toBeDefined();

    await user.click(within(alert).getByRole('button', { name: 'Tentar de novo' }));
    await closed();
    // A mesma lista: com os que já saíram, o Rust ainda corrige o índice se for preciso.
    expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
      [BACKUP.path, 'logs'],
      [BACKUP.path, 'logs'],
    ]);
  });

  it('desmarcar o recusado o deixa fora da nova tentativa, que fecha sem aviso de "0 arquivo"', async () => {
    const user = userEvent.setup();
    let attempts = 0;
    const { backend, disk } = renderAlert([BACKUP, LOGS], {
      pack_hygiene_fix: () => {
        attempts += 1;
        // O que sobrou para repetir já saiu na primeira: o Rust só confere o índice.
        if (attempts > 1) return [];
        disk.items = [LOGS];
        return ipcError(trashFailed('logs'));
      },
    });
    const dialog = await openDialog(user);
    await user.click(screen.getByRole('button', { name: 'Limpar 2 arquivos' }));
    const alert = await within(dialog).findByRole('alert');
    await user.click(checkbox('logs'));
    await user.click(within(alert).getByRole('button', { name: 'Tentar de novo' }));

    await waitFor(() => {
      expect(backend.callsOf('pack_hygiene_fix').map((call) => call.args.paths)).toEqual([
        [BACKUP.path, 'logs'],
        [BACKUP.path],
      ]);
    });
    await closed();
    expect(screen.queryByText(/^0 arquivos? limpo/)).toBeNull();
  });

  it('não fecha enquanto limpa, para a falha não se perder, e reabre sem o erro antigo', async () => {
    const user = userEvent.setup();
    const fix = deferred<string[]>();
    renderAlert([LOGS], { pack_hygiene_fix: () => fix.promise });
    const dialog = await openDialog(user);
    await user.click(screen.getByRole('button', { name: 'Limpar 1 arquivo' }));
    await user.keyboard('{Escape}');
    expect(screen.getByRole('dialog')).toBe(dialog);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Cancelar' }).disabled).toBe(true);

    act(() => {
      fix.fail(trashFailed('logs'));
    });
    expect(await within(dialog).findByRole('alert')).toBeDefined();

    await user.keyboard('{Escape}');
    await closed();
    const reopened = await openDialog(user);
    expect(within(reopened).queryByRole('alert')).toBeNull();
    expect(checkbox('logs').checked).toBe(true);
  });

  it('mostra a falha mesmo quando a releitura não encontra mais nada', async () => {
    const user = userEvent.setup();
    const { disk } = renderAlert([LOGS], {
      pack_hygiene_fix: () => {
        disk.items = [];
        return ipcError(trashFailed('logs'));
      },
    });
    await openDialog(user);
    await user.click(screen.getByRole('button', { name: 'Limpar 1 arquivo' }));

    const dialog = await screen.findByRole('dialog', { name: 'Limpar a pasta do pack' });
    const alert = await within(dialog).findByRole('alert');
    expect(within(alert).getByRole('button', { name: 'Tentar de novo' })).toBeDefined();
    expect(within(dialog).queryByRole('table')).toBeNull();
  });
});
