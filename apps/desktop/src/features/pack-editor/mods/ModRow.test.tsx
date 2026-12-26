/**
 * Ícone da linha da lista de Mods (SPEC T06; dono-2612-7): a imagem do projeto quando o item a
 * tem, com o desenho gerado do nome como reserva.
 */
import { fireEvent } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { axeComponent } from '../../../test/axe';
import { renderWithProviders } from '../../../test/render';
import type { InventoryItem } from '../../../lib/ipc/bindings';
import { AE2, SODIUM } from '../editor.fixtures';
import { ModRow } from './ModRow';

const ICON = 'https://cdn.modrinth.com/data/AANobbMI/icon.png';

// A marca de problema lê o pack da rota; aqui não há rota e ela não interessa.
vi.mock('../../diagnostics/components/ProblemMark', () => ({ ProblemMark: () => null }));

/** Nada a fazer: os testes só olham o ícone. */
const ignore = vi.fn();

function renderRow(item: InventoryItem) {
  const { container } = renderWithProviders(
    <table>
      <thead>
        <tr>
          {['Selecionar', 'Nome', 'Versão', 'Fonte', 'Lado'].map((name) => (
            <th key={name}>{name}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        <ModRow
          item={item}
          selected={false}
          sideBusy={false}
          onToggle={ignore}
          onOpen={ignore}
          onSide={ignore}
          onShowError={ignore}
          onOpenFile={ignore}
        />
      </tbody>
    </table>,
  );
  return {
    container,
    drawing: () => container.querySelector('.modrow__name .tile svg'),
    image: () => container.querySelector('.modrow__name img'),
  };
}

describe('ícone da linha de mod', () => {
  it('dono-2612-7: a linha mostra a imagem do mod, com o desenho gerado como reserva', async () => {
    const row = renderRow({ ...SODIUM, iconUrl: ICON });
    const image = row.image();
    expect(image?.getAttribute('src')).toBe(ICON);
    expect(row.drawing()).not.toBeNull();
    expect(await axeComponent(row.container)).toHaveNoViolations();
    if (image) fireEvent.error(image);
    expect(row.image()).toBeNull();
    expect(row.drawing()).not.toBeNull();
  });

  it('sem imagem na fonte, o desenho gerado do nome', () => {
    const row = renderRow(AE2);
    expect(row.image()).toBeNull();
    expect(row.drawing()).not.toBeNull();
  });
});
