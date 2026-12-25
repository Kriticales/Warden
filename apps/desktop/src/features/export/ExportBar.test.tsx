/**
 * A barra de Exportar (presa embaixo da área): em cada formato, o erro ou o andamento e o botão
 * ficam num contêiner só, separado dos painéis e filho direto da página. A barra presa não sobe
 * acima do começo de quem a contém: dentro de outro contêiner, ela só apareceria depois de rolar.
 * A posição na tela é medida no E2E (`e2e/export-formats.e2e.ts`).
 */
import { act, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import type {
  ExportPreview,
  OperationSnapshot,
  PackId,
  PrismAnalysis,
  ServerPackInfo,
} from '../../lib/ipc/bindings';
import { deferred, ipcError } from '../../test/backend';
import { makeAppError, makeOperation } from '../../test/factories';
import { renderApp } from '../../test/render';
import { editorBackend } from '../pack-editor/testing';

const PREVIEW: ExportPreview = {
  files: [],
  folders: [],
  bytes: 0,
  references: 0,
  preflight: { hygiene: [], unsavedChanges: false, diagnosticErrors: null },
};

const PRISM: PrismAnalysis = {
  version: '1.2.0',
  minecraft: '1.21.1',
  loader: 'fabric 0.16.5',
  modrinth: 40,
  curseforge: 3,
  links: 1,
  overrides: 12,
  untrusted: 4,
  curseforgeKeyMissing: false,
  blocked: [],
  localFiles: [],
};

const CONTENTS = { folders: [], serverItems: 3, thirdParty: 0 };
const SERVER: ServerPackInfo = {
  current: {
    version: '1.4.0',
    minecraft: '1.20.1',
    loader: 'Forge 47.3.0',
    loaderSupported: true,
    clientOnly: [],
    clientOnlyCount: 0,
    clientFiles: 0,
    kubejsClientScripts: false,
    serverOverrides: 0,
    link: CONTENTS,
    embedded: CONTENTS,
    manualDownloads: [],
    curseforgeKeyMissing: false,
  },
  published: null,
  linkUnavailable: 'notPublished',
  recommendedMemoryMb: 4096,
  eulaAcceptedAt: null,
};

const FORMATS = [
  {
    name: 'Pasta packwiz',
    radio: /^Pasta packwiz/,
    button: 'Exportar…',
    panel: '3. O que vai no pack',
    run: 'export_run',
    operation: 'export.run',
  },
  {
    name: 'Instância pronta para o Prism',
    radio: /^Instância pronta para o Prism/,
    button: 'Gerar instância…',
    panel: 'O que vai no arquivo',
    run: 'prism_run',
    operation: 'export.prism',
  },
  {
    name: 'Pacote para servidor',
    radio: /^Pacote para servidor/,
    button: 'Gerar pacote para servidor…',
    panel: 'O que vai no pacote',
    run: 'server_pack_run',
    operation: 'export.serverPack',
  },
] as const;

type Format = (typeof FORMATS)[number];

function operationOf(format: Format, packId: PackId): OperationSnapshot {
  return makeOperation({
    id: 'exportar-1',
    kind: format.operation,
    packId,
    cancellable: true,
    finishedAtMs: null,
  });
}

async function openFormat(
  format: Format,
  run: () => unknown,
  operations: (packId: PackId) => OperationSnapshot[] = () => [],
) {
  const { backend, url, row } = editorBackend({
    handlers: {
      export_preview: () => PREVIEW,
      prism_analyze: () => PRISM,
      server_pack_analyze: () => SERVER,
      operations_list: () => operations(row.id),
      [format.run]: run,
    },
  });
  renderApp(`${url}/exportar`);
  const user = userEvent.setup();
  await user.click(await screen.findByRole('radio', { name: format.radio }, { timeout: 10_000 }));
  const button = await screen.findByRole('button', { name: format.button });
  return { backend, user, button, packId: row.id };
}

/** O contêiner tem o que `inside` diz, nenhum painel, e a página é o pai dele. */
function expectBar(bar: HTMLElement | null, format: Format) {
  if (!bar) throw new Error('sem contêiner');
  expect(within(bar).queryByRole('region', { name: format.panel })).toBeNull();
  expect(screen.getByRole('region', { name: format.panel }).parentElement).toBe(bar.parentElement);
  expect(screen.getByRole('region', { name: '2. Formato' }).parentElement).toBe(bar.parentElement);
}

describe('Barra de Exportar', () => {
  it.each(FORMATS)('$name: o erro aparece na barra, junto do botão', async (format) => {
    const { user, button } = await openFormat(format, () =>
      ipcError(makeAppError({ domain: 'export', code: 'DESTINATION_NOT_EMPTY' })),
    );
    await user.click(button);
    const bar = (await screen.findByRole('alert')).parentElement;
    expectBar(bar, format);
    expect(bar?.contains(screen.getByRole('button', { name: format.button }))).toBe(true);
  });

  it.each(FORMATS)('$name: o andamento e o Cancelar aparecem na barra', async (format) => {
    const pending = deferred<null>();
    let running = false;
    const { backend, user, button, packId } = await openFormat(
      format,
      () => pending.promise,
      (id) => (running ? [operationOf(format, id)] : []),
    );
    await user.click(button);
    running = true;
    await act(async () => {
      await backend.emit('operation-updated', operationOf(format, packId));
    });
    const main = screen.getByRole('main');
    const progress = await within(main).findByRole('progressbar');
    const cancel = within(main).getByRole('button', { name: 'Cancelar' });
    const panel = screen.getByRole('region', { name: format.panel });
    const bar = Array.from(panel.parentElement?.children ?? []).find((child) =>
      child.contains(progress),
    );
    expectBar(bar as HTMLElement, format);
    expect(bar?.contains(cancel)).toBe(true);

    running = false;
    await act(async () => {
      pending.resolve(null);
      await backend.emit('operation-updated', {
        ...operationOf(format, packId),
        finishedAtMs: 1,
      });
    });
  });
});
