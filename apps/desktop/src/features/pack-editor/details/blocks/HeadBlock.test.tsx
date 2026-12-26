/**
 * Ícone do cabeçalho dos detalhes (SPEC T07; dono-2612-7): na captura do dono o quadrado estava
 * vazio, porque a imagem ainda não tinha chegado e nada aparecia no lugar dela.
 */
import { fireEvent } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { renderWithProviders } from '../../../../test/render';
import { SODIUM } from '../../editor.fixtures';
import { HeadBlock } from './HeadBlock';

const ICON = 'https://cdn.modrinth.com/data/AANobbMI/icon.png';

describe('ícone dos detalhes', () => {
  it('dono-2612-7: o quadrado nunca fica vazio enquanto a imagem não chega', () => {
    const { container } = renderWithProviders(
      <HeadBlock
        packId="3c5b7f04-2f0e-4d0b-8a57-51f3a0c9d201"
        item={{ ...SODIUM, iconUrl: ICON }}
        details={undefined}
      />,
    );
    const image = container.querySelector('.itemhead img');
    expect(image?.getAttribute('src')).toBe(ICON);
    expect(container.querySelector('.itemhead .tile--xl svg')).not.toBeNull();
    if (image) fireEvent.load(image);
    expect(container.querySelector('.itemhead .tile--xl svg')).toBeNull();
    expect(container.querySelector('.itemhead img')).toBe(image);
  });
});
