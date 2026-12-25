/**
 * O foco de um painel da coluna da direita (DESIGN-SYSTEM, contrato de teclado): ao abrir, vai
 * para o título; ao fechar pelo painel, volta para quem abriu.
 */
import { type RefObject, useEffect, useRef } from 'react';

export interface PanelFocus {
  /** O título do painel (com `tabIndex={-1}`). */
  heading: RefObject<HTMLHeadingElement | null>;
  /** Devolve o foco a quem abriu, se ele ainda está na tela. Chamado ao fechar pelo painel. */
  restore: () => void;
}

/**
 * `takesFocus` falso quando o painel abriu sozinho (um link colado, com a pessoa ainda no campo
 * de busca): o foco não sai de onde está, e fechar o devolve para lá.
 */
export function usePanelFocus(takesFocus: boolean): PanelFocus {
  const heading = useRef<HTMLHeadingElement>(null);
  const opener = useRef<Element | null>(null);

  useEffect(() => {
    // No modo estrito o efeito roda duas vezes: na segunda o foco já está no título.
    if (document.activeElement !== heading.current) opener.current = document.activeElement;
    if (takesFocus) heading.current?.focus();
  }, [takesFocus]);

  const restore = () => {
    const target = opener.current;
    if (target instanceof HTMLElement && target.isConnected) target.focus();
  };

  return { heading, restore };
}
