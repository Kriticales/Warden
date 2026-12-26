/**
 * O ícone do projeto em cada tela de Adicionar (dono-2612-7b): o desenho gerado do nome fica à
 * vista até a imagem chegar e volta se ela falhar, na caixa do tamanho de cada lugar. O
 * comportamento do ícone em si está em `components/common/ItemIcon.test.tsx`; aqui, que cada tela
 * o usa. O jsdom não baixa imagens: cada teste dispara `load` ou `error` na hora certa.
 */
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { mockBackend } from '../../test/backend';
import { nextPackId } from '../../test/factories';
import { renderWithProviders } from '../../test/render';
import {
  makeGallery,
  makeNode,
  makePlan,
  makePreview,
  makeResult,
  makeVersions,
} from './add.fixtures';
import { DependenciesDialog } from './dependencies/DependenciesDialog';
import { ModpackPanel } from './modpacks/ModpackPanel';
import { ModpackRow } from './modpacks/ModpackRow';
import { Preview } from './preview/Preview';
import type { ViewMode } from './results/model';
import { ResultsView } from './results/ResultsView';

const ICON = 'https://cdn.modrinth.com/data/AANobbMI/icon.png';
const TARGET = { minecraft: '1.21.1', loader: 'fabric' };

interface Place {
  name: string;
  /** A classe do tamanho da caixa neste lugar. */
  size: string;
  /** Mostra a tela com o endereço e devolve o elemento em que o ícone fica. */
  open: (iconUrl: string) => Promise<Element | null>;
}

function renderResults(view: ViewMode, iconUrl: string) {
  return renderWithProviders(
    <ResultsView
      view={view}
      groups={[
        { key: 'resultados', title: 'Resultados', items: [makeResult({ iconUrl })], total: null },
      ]}
      options={{ hideLibraries: false, showInPack: true, inventoryKeys: new Set() }}
      selected={new Map()}
      currentKey={null}
      onToggle={vi.fn()}
      onOpen={vi.fn()}
      onShowLibraries={vi.fn()}
      sort="relevance"
      onSort={vi.fn()}
    />,
  ).container;
}

async function openDialog(iconUrl: string) {
  mockBackend({ add_plan: () => makePlan({ nodes: [makeNode({ iconUrl })] }) });
  renderWithProviders(
    <DependenciesDialog
      packId={nextPackId()}
      request={{
        choices: [{ source: 'modrinth', projectId: 'mOgUt4GM', versionId: null }],
        titles: ['Mod Menu'],
      }}
      target={TARGET}
      onClose={vi.fn()}
      onAdded={vi.fn()}
    />,
  );
  const dialog = await screen.findByRole('dialog');
  const tree = await within(dialog).findByRole('table');
  const name = within(tree).getByRole('button', { name: 'Mod Menu' });
  return { dialog, name };
}

const PLACES: Place[] = [
  {
    name: 'busca, lista',
    size: 'tile--sm',
    open: (iconUrl) => Promise.resolve(renderResults('lista', iconUrl).querySelector('.tname')),
  },
  {
    name: 'busca, cartões',
    size: 'tile--lg',
    open: (iconUrl) => Promise.resolve(renderResults('cartoes', iconUrl).querySelector('.mcard')),
  },
  {
    name: 'pré-visualização',
    size: 'tile--xl',
    open: (iconUrl) => {
      mockBackend({
        project_details: () => makePreview({ iconUrl }),
        project_versions: () => makeVersions(),
        project_gallery: () => makeGallery(),
        version_dependencies: () => ({ items: [] }),
        version_notes: () => null,
      });
      const { container } = renderWithProviders(
        <Preview
          packId={nextPackId()}
          result={makeResult({ iconUrl })}
          inPack={false}
          kind="mod"
          target={TARGET}
          onAdd={vi.fn()}
        />,
      );
      return Promise.resolve(container.querySelector('.disc__preview > .row'));
    },
  },
  {
    name: 'linha de modpack',
    size: 'tile--lg',
    open: (iconUrl) =>
      Promise.resolve(
        renderWithProviders(
          <ModpackRow result={makeResult({ iconUrl })} current={false} onOpen={vi.fn()} />,
        ).container.querySelector('.drow'),
      ),
  },
  {
    name: 'painel do modpack',
    size: 'tile--xl',
    open: (iconUrl) => {
      mockBackend({ modpack_contents: () => new Promise(() => undefined) });
      const { container } = renderWithProviders(
        <ModpackPanel
          packId={nextPackId()}
          result={makeResult({ iconUrl })}
          target={TARGET}
          inventoryKeys={new Set()}
          onAdd={vi.fn()}
          takesFocus={false}
          onClose={vi.fn()}
        />,
      );
      return Promise.resolve(container.querySelector('.disc__preview > .row'));
    },
  },
  {
    name: 'Adicionar itens, árvore',
    size: 'tile--sm',
    open: async (iconUrl) => (await openDialog(iconUrl)).name.closest('[role="row"]'),
  },
  {
    name: 'Adicionar itens, detalhe',
    size: 'tile--lg',
    open: async (iconUrl) => {
      const { dialog, name } = await openDialog(iconUrl);
      await userEvent.click(name);
      await waitFor(() => {
        expect(dialog.querySelector('.d2__head')).not.toBeNull();
      });
      return dialog.querySelector('.d2__head');
    },
  },
];

describe('ícone do projeto nas telas de Adicionar', () => {
  it.each(PLACES)(
    '$name: o desenho à vista até a imagem chegar, e de volta se ela falhar',
    async ({ size, open }) => {
      const place = await open(ICON);
      const box = () => place?.querySelector('.tile') ?? null;
      const image = () => place?.querySelector('img') ?? null;
      const pending = image();
      if (!pending) throw new Error('o ícone não tem imagem');
      expect(pending.getAttribute('src')).toBe(ICON);
      expect(box()?.querySelector('svg')).not.toBeNull();
      expect(box()?.classList.contains(size)).toBe(true);

      const before = box();
      fireEvent.load(pending);
      expect(box()).toBe(before);
      expect(box()?.contains(image())).toBe(true);
      expect(box()?.querySelector('svg')).toBeNull();

      fireEvent.error(pending);
      expect(image()).toBeNull();
      expect(box()?.querySelector('svg')).not.toBeNull();
      expect(box()?.classList.contains(size)).toBe(true);
    },
  );

  it.each(PLACES)('$name: endereço que não é https não vira imagem', async ({ open }) => {
    const place = await open('http://cdn.modrinth.com/data/AANobbMI/icon.png');
    expect(place?.querySelector('img')).toBeNull();
    expect(place?.querySelector('.tile svg')).not.toBeNull();
  });
});
