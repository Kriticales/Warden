/** Se a pessoa pediu "reduzir movimento" no sistema. */
export const reducedMotion = (): boolean =>
  typeof window.matchMedia === 'function' &&
  window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * Leva `element` ao topo de `box`, a caixa de rolagem em que ele está, e não mexe em mais nada.
 *
 * O `scrollIntoView` do navegador rola também todos os blocos em volta que consigam rolar, até os
 * de `overflow: hidden`, que não têm barra para a pessoa desfazer. Como ele, esta função respeita o
 * `scroll-padding-top` da caixa (o espaço de um cabeçalho preso no topo dela).
 */
export function scrollWithin(box: HTMLElement, element: HTMLElement): void {
  const padding = Number.parseFloat(getComputedStyle(box).scrollPaddingTop) || 0;
  const distance =
    element.getBoundingClientRect().top - box.getBoundingClientRect().top - box.clientTop;
  box.scrollTo({
    top: box.scrollTop + distance - padding,
    behavior: reducedMotion() ? 'auto' : 'smooth',
  });
}
