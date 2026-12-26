import { afterEach, describe, expect, it, vi } from 'vitest';

import { scrollWithin } from './scroll-within';

/** Uma caixa que começa em y = 100, já rolada 40 px, com um elemento em y = 700. */
function setup(boxStyle = '') {
  const box = document.createElement('div');
  box.setAttribute('style', boxStyle);
  const element = document.createElement('section');
  box.append(element);
  document.body.append(box);
  const scrollTo = vi.fn();
  // O jsdom não tem `scrollTo` nos elementos nem calcula posições.
  box.scrollTo = scrollTo;
  box.scrollTop = 40;
  vi.spyOn(box, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 100, 380, 500));
  vi.spyOn(element, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 700, 380, 200));
  return { box, element, scrollTo };
}

describe('scrollWithin', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  });

  it('leva o elemento ao topo da caixa, a partir do quanto ela já rolou', () => {
    const { box, element, scrollTo } = setup();
    scrollWithin(box, element);
    expect(scrollTo).toHaveBeenCalledExactlyOnceWith({ top: 640, behavior: 'smooth' });
  });

  it('desconta a borda e o `scroll-padding-top` da caixa', () => {
    const { box, element, scrollTo } = setup('scroll-padding-top: 56px');
    vi.spyOn(box, 'clientTop', 'get').mockReturnValue(2);
    scrollWithin(box, element);
    expect(scrollTo).toHaveBeenCalledExactlyOnceWith({ top: 582, behavior: 'smooth' });
  });

  it('com "reduzir movimento" a rolagem é imediata', () => {
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: query === '(prefers-reduced-motion: reduce)',
    }));
    const { box, element, scrollTo } = setup();
    scrollWithin(box, element);
    expect(scrollTo).toHaveBeenCalledExactlyOnceWith({ top: 640, behavior: 'auto' });
  });
});
