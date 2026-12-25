/**
 * Cabeçalho de página numa faixa só (DESIGN-SYSTEM §5; ADR-0160): título e resumo na mesma linha,
 * ações depois. O resumo pode ser cortado com reticências: o texto inteiro fica na dica.
 */
import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { PageHead } from './PageHead';

const LONG =
  'Salvar versão guarda o pack só neste computador. Os jogadores só recebem as versões que você publica.';

/** Se `a` vem antes de `b` no documento (ordem de leitura e de foco). */
function comesBefore(a: Element, b: Element): boolean {
  return (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
}

describe('PageHead', () => {
  it('título e resumo dividem a linha, o resumo inteiro fica na dica e as ações vêm depois', () => {
    render(<PageHead title="Histórico" sub={LONG} actions={<button>Verificar</button>} />);
    const title = screen.getByRole('heading', { level: 1, name: 'Histórico' });
    const sub = screen.getByText(LONG);
    const action = screen.getByRole('button', { name: 'Verificar' });

    expect(sub.title).toBe(LONG);
    expect(sub.parentElement).toBe(title.parentElement);
    expect(title.parentElement?.contains(action)).toBe(false);
    expect(comesBefore(title, sub)).toBe(true);
    expect(comesBefore(sub, action)).toBe(true);
  });

  it('resumo com elementos: a dica traz o texto dele e acompanha a mudança', () => {
    const { container, rerender } = render(
      <PageHead
        title="Teste"
        sub={
          <>
            Porta <b>25565</b>
          </>
        }
      />,
    );
    const sub = () => container.querySelector('p');
    expect(sub()?.title).toBe('Porta 25565');
    rerender(
      <PageHead
        title="Teste"
        sub={
          <>
            Porta <b>25570</b>
          </>
        }
      />,
    );
    expect(sub()?.title).toBe('Porta 25570');
  });

  it('o voltar vem antes do título e fora da linha dele; sem resumo não sobra parágrafo', () => {
    const { container } = render(
      <PageHead title="Detalhes" back={<a href="#mods">Voltar para Mods</a>} />,
    );
    const title = screen.getByRole('heading', { level: 1, name: 'Detalhes' });
    const back = screen.getByRole('link', { name: 'Voltar para Mods' });
    expect(comesBefore(back, title)).toBe(true);
    expect(title.parentElement?.contains(back)).toBe(false);
    expect(container.querySelector('p')).toBeNull();
  });
});
