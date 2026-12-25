/**
 * Cabeçalho de página (DESIGN-SYSTEM §5; ADR-0160), numa faixa só: título curto em pixel, o
 * resumo do que há ali na mesma linha e as ações à direita. Sem espaço, o resumo é cortado com
 * reticências e as ações descem de linha; nenhuma ação some. O título recebe o foco quando a tela
 * muda (`data-page-title`).
 */
import { useLayoutEffect, useRef, type ReactNode } from 'react';

import { cn } from '../../lib/cn';
import { PAGE_TITLE_ATTRIBUTE } from './focus';

export interface PageHeadProps {
  title: ReactNode;
  sub?: ReactNode;
  actions?: ReactNode;
  /** Título em Manrope em vez de pixel (frases longas). */
  sans?: boolean;
  /** "← Voltar para …" acima do título, nas subpáginas. */
  back?: ReactNode;
}

export function PageHead({ title, sub, actions, sans = false, back }: PageHeadProps) {
  return (
    <div className="pagehead">
      {back ? <div className="back-link">{back}</div> : null}
      <div className="pagehead__line">
        <PageTitle className={cn('pagehead__title', sans && 'pagehead__title--sans')}>
          {title}
        </PageTitle>
        {sub ? <PageSub>{sub}</PageSub> : null}
      </div>
      {actions ? <div className="pagehead__actions">{actions}</div> : null}
    </div>
  );
}

/** O resumo, com o texto inteiro na dica: na tela ele pode estar cortado. */
function PageSub({ children }: { children: ReactNode }) {
  const ref = useRef<HTMLParagraphElement>(null);
  // O resumo pode ter elementos; o texto da dica sai do que foi desenhado, a cada mudança.
  useLayoutEffect(() => {
    if (ref.current) ref.current.title = ref.current.textContent;
  });
  return (
    <p className="pagehead__sub" ref={ref}>
      {children}
    </p>
  );
}

/** O `<h1>` da tela, focável por script (sem anel de foco). */
export function PageTitle({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <h1 className={className} tabIndex={-1} {...{ [PAGE_TITLE_ATTRIBUTE]: '' }}>
      {children}
    </h1>
  );
}
