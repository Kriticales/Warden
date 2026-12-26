/**
 * Ícone de um item do pack (dono-2612-7): a imagem do projeto com o desenho gerado do nome como
 * reserva. O jsdom não baixa imagens: cada teste dispara `load` ou `error` na hora certa.
 */
import { fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { axeComponent } from '../../test/axe';
import { ItemIcon } from './ItemIcon';

const MODRINTH = 'https://cdn.modrinth.com/data/AANobbMI/icon.png';

afterEach(() => {
  vi.restoreAllMocks();
});

function renderIcon(url: string | null) {
  const { container, rerender } = render(<ItemIcon url={url} name="Sodium" size="xl" />);
  return {
    container,
    show: (next: string | null) => {
      rerender(<ItemIcon url={next} name="Sodium" size="xl" />);
    },
    tile: () => container.querySelector('.tile'),
    drawing: () => container.querySelector('.tile svg'),
    image: () => container.querySelector('img'),
  };
}

/** A imagem montada; falha se não houver. */
function imageOf(icon: ReturnType<typeof renderIcon>): HTMLImageElement {
  const image = icon.image();
  if (!image) throw new Error('o ícone não tem imagem');
  return image;
}

describe('ItemIcon', () => {
  it('sem endereço, o desenho gerado do nome', () => {
    const icon = renderIcon(null);
    expect(icon.image()).toBeNull();
    expect(icon.drawing()).not.toBeNull();
    expect(icon.tile()?.className).toBe('tile tile--xl');
  });

  it('enquanto a imagem não chega, o desenho gerado continua à vista', () => {
    const icon = renderIcon(MODRINTH);
    expect(imageOf(icon).getAttribute('src')).toBe(MODRINTH);
    expect(icon.drawing()).not.toBeNull();
    expect(imageOf(icon).classList.contains('is-loaded')).toBe(false);
  });

  it('com a imagem pronta, só ela, na mesma caixa', () => {
    const icon = renderIcon(MODRINTH);
    const box = icon.tile();
    fireEvent.load(imageOf(icon));
    expect(imageOf(icon).classList.contains('is-loaded')).toBe(true);
    expect(icon.drawing()).toBeNull();
    expect(icon.tile()).toBe(box);
    expect(box?.classList.contains('tile--xl')).toBe(true);
  });

  it('imagem que já está na memória do navegador aparece sem passar pelo desenho', () => {
    vi.spyOn(HTMLImageElement.prototype, 'complete', 'get').mockReturnValue(true);
    vi.spyOn(HTMLImageElement.prototype, 'naturalWidth', 'get').mockReturnValue(96);
    const icon = renderIcon(MODRINTH);
    expect(icon.drawing()).toBeNull();
    expect(imageOf(icon).classList.contains('is-loaded')).toBe(true);
  });

  it('se a imagem falhar, volta o desenho; um endereço novo é tentado de novo', () => {
    const icon = renderIcon(MODRINTH);
    fireEvent.error(imageOf(icon));
    expect(icon.image()).toBeNull();
    expect(icon.drawing()).not.toBeNull();
    const other = 'https://cdn.modrinth.com/data/AANobbMI/icon-2.png';
    icon.show(other);
    expect(imageOf(icon).getAttribute('src')).toBe(other);
    expect(icon.drawing()).not.toBeNull();
  });

  it('imagem da CurseForge passa pelo protocolo warden-img', () => {
    const icon = renderIcon('https://media.forgecdn.net/avatars/thumbnails/1/2/64/64/ae2.png');
    expect(imageOf(icon).getAttribute('src')).toMatch(/^warden-img:\/\/localhost\//);
  });

  it.each([
    'http://cdn.modrinth.com/icon.png',
    'data:image/png;base64,AAAA',
    'file:///C:/icone.png',
    'javascript:alert(1)',
    'icone.png',
  ])('endereço que não é https nem warden-img é recusado: %s', (url) => {
    const icon = renderIcon(url);
    expect(icon.image()).toBeNull();
    expect(icon.drawing()).not.toBeNull();
  });

  it('é decorativa, preguiçosa e não se arrasta; passa no axe', async () => {
    const icon = renderIcon(MODRINTH);
    const image = imageOf(icon);
    expect(image.getAttribute('alt')).toBe('');
    expect(image.getAttribute('loading')).toBe('lazy');
    expect(image.getAttribute('decoding')).toBe('async');
    expect(image.getAttribute('draggable')).toBe('false');
    expect(icon.tile()?.getAttribute('aria-hidden')).toBe('true');
    expect(await axeComponent(icon.container)).toHaveNoViolations();
  });
});
