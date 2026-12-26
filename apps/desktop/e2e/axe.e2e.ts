/**
 * A ajuda do axe dos E2E (`axe.ts`) no WebView real: um aviso que entra no meio da medição não
 * reprova pelo contraste do meio da animação, e o que está errado na tela parada continua
 * reprovando.
 *
 * O aviso de teste fica fixo no canto, com as cores do `.toast` (título `--color-text` sobre
 * `--color-surface-2`). A entrada do título é uma animação de opacidade (Web Animations, que não
 * dispara `animationstart`) posta na tela logo antes de o axe começar e terminada logo depois que
 * ele acaba, como acontece com os avisos no WebKitGTK: o axe mede o título com opacidade 0,3
 * (contraste ~2,5:1) e nada sobra em `document.getAnimations()`.
 *
 * Não grava as próprias configurações: usa a tela em que os arquivos anteriores (ordem alfabética)
 * deixam o app. Na CI, fica na primeira fatia, com os mesmos arquivos antes dele (ADR-0198).
 */
import { $, browser, expect } from '@wdio/globals';

import { seriousViolationSummaries } from './axe';

/** Cores do aviso parado: as do `.toast` (contraste ~14:1). */
const GOOD = { color: '#e4f3ef', background: '#0e2630' };
/** Texto apagado sobre o mesmo fundo (contraste ~1,5:1): erro de verdade. */
const BAD = { color: '#24414a', background: '#0e2630' };

type Colors = typeof GOOD;

/**
 * Como o aviso se mexe durante a medição: entrando, saindo, meio transparente sem animação
 * nenhuma à vista (a entrada que escapa no WebKitGTK) ou numa animação finita que passa do prazo.
 */
type Motion = 'entering' | 'leaving' | 'unseen' | 'lasting';

/**
 * Põe na página a função que mostra o aviso de teste (`window.__axeNotice`); ela devolve o título,
 * que é o que entra com a animação.
 */
async function defineNotice(): Promise<void> {
  await browser.execute(() => {
    const page = window as unknown as { __axeNotice?: (palette: Colors) => HTMLElement };
    page.__axeNotice = (palette) => {
      document.querySelector('[data-axe-test]')?.remove();
      const notice = document.createElement('div');
      notice.dataset.axeTest = 'aviso';
      Object.assign(notice.style, {
        position: 'fixed',
        left: '24px',
        top: '24px',
        zIndex: '9999',
        padding: '12px',
        background: palette.background,
      });
      const title = document.createElement('strong');
      title.textContent = 'Concluída: Ler arquivos do computador';
      title.style.color = palette.color;
      notice.append(title);
      document.body.append(notice);
      return title;
    };
  });
}

/** Um aviso parado (sem animação) com as cores dadas. */
async function stillNotice(colors: Colors): Promise<void> {
  await browser.execute((palette: Colors) => {
    (window as unknown as { __axeNotice: (palette: Colors) => HTMLElement }).__axeNotice(palette);
  }, colors);
}

/**
 * Nas próximas `times` medições, logo antes de o axe começar, põe na tela um aviso com as cores
 * dadas, entrando (opacidade 0,3 → 1), ou, com `leaving`, faz o aviso que já está na tela começar
 * a sair como o Radix faz (`data-state="closed"` e opacidade 0,3 → 0). A animação termina logo
 * depois que o axe acaba. Com `unseen`, o aviso que já está na tela só fica com opacidade 0,3
 * enquanto o axe roda; com `lasting`, começa uma animação que não acaba antes do prazo da ajuda. As
 * primeiras `skip` medições rodam sem nada disso.
 */
async function noticeDuringRuns(
  colors: Colors,
  times: number,
  motion: Motion = 'entering',
  skip = 0,
): Promise<void> {
  await browser.execute(
    (palette: Colors, count: number, kind: Motion, still: number) => {
      const state = window as unknown as { __axeHook?: { still: number; left: number } };
      state.__axeHook = { still, left: count };
      interface Axe {
        run: (...args: unknown[]) => Promise<unknown>;
      }
      let current: Axe | undefined;
      const wrapped = new WeakSet<Axe>();
      // A ajuda injeta o axe de novo a cada medição; o `run` de cada cópia só existe depois que
      // ela termina de se montar, então a troca é feita quando a ajuda pega o `axe`.
      const wrap = (axe: Axe) => {
        wrapped.add(axe);
        const run = axe.run.bind(axe);
        axe.run = async (...args: unknown[]) => {
          const hook = state.__axeHook;
          if (!hook || hook.left === 0) return run(...args);
          if (hook.still > 0) {
            hook.still -= 1;
            return run(...args);
          }
          hook.left -= 1;
          const title =
            kind !== 'entering'
              ? document.querySelector<HTMLElement>('[data-axe-test] strong')
              : (
                  window as unknown as { __axeNotice: (palette: Colors) => HTMLElement }
                ).__axeNotice(palette);
          if (!title) throw new Error('o aviso de teste não está na tela');
          if (kind === 'unseen') {
            title.style.opacity = '0.3';
            try {
              return await run(...args);
            } finally {
              title.style.opacity = '';
            }
          }
          const leave = kind === 'leaving';
          if (leave && title.parentElement) title.parentElement.dataset.state = 'closed';
          const moving = title.animate(
            leave ? [{ opacity: 0.3 }, { opacity: 0 }] : [{ opacity: 0.3 }, { opacity: 1 }],
            { duration: 60_000 },
          );
          try {
            return await run(...args);
          } finally {
            if (kind !== 'lasting') moving.finish();
          }
        };
      };
      Object.defineProperty(window, 'axe', {
        configurable: true,
        get: () => {
          if (current && !wrapped.has(current)) wrap(current);
          return current;
        },
        set: (value: Axe) => {
          current = value;
        },
      });
    },
    colors,
    times,
    motion,
    skip,
  );
}

describe('axe dos E2E: avisos animados (axe.ts)', () => {
  before(async () => {
    // A tela em que o app abre (Meus packs, ou o que o teste anterior deixou).
    await $('main#conteudo h1').waitForDisplayed({ timeout: 30_000 });
    await defineNotice();
  });

  afterEach(async () => {
    await browser.execute(() => {
      const state = window as unknown as { __axeHook?: { left: number } };
      delete state.__axeHook;
      document.querySelector('[data-axe-test]')?.remove();
    });
  });

  it('a tela inicial, parada, não tem violação', async () => {
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('um aviso parado com contraste ruim reprova', async () => {
    await stillNotice(BAD);
    expect(await seriousViolationSummaries()).toEqual([expect.stringMatching(/^color-contrast: /)]);
  });

  it('um aviso que entra durante a medição é medido de novo, parado, e passa', async () => {
    await noticeDuringRuns(GOOD, 1);
    expect(await seriousViolationSummaries()).toEqual([]);
    // O aviso ficou na tela e foi medido parado.
    await expect($('[data-axe-test]')).toBeDisplayed();
  });

  it('um aviso que entra durante a medição e para com contraste ruim reprova', async () => {
    // Na segunda medição o aviso já parou, com as mesmas cores ruins.
    await noticeDuringRuns(BAD, 1);
    expect(await seriousViolationSummaries()).toEqual([expect.stringMatching(/^color-contrast: /)]);
  });

  it('um aviso que começa a sair durante a medição é medido de novo e passa', async () => {
    await stillNotice(GOOD);
    await noticeDuringRuns(GOOD, 1, 'leaving');
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('uma reprovação que não se repete na medição seguinte não vale', async () => {
    await stillNotice(GOOD);
    await noticeDuringRuns(GOOD, 1, 'unseen');
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('uma tela que se mexe em 8 medições seguidas e depois para é medida e passa', async () => {
    await noticeDuringRuns(GOOD, 8);
    expect(await seriousViolationSummaries()).toEqual([]);
    await expect($('[data-axe-test]')).toBeDisplayed();
  });

  it('se a tela se mexe até o fim do prazo, falha dizendo o que se mexeu', async () => {
    // Uma contagem que não acaba antes do prazo.
    await noticeDuringRuns(GOOD, Number.MAX_SAFE_INTEGER);
    expect(await seriousViolationSummaries()).toEqual([
      expect.stringMatching(/^tela-sem-parar: .*animação em strong/),
    ]);
  });

  it('se o prazo acaba esperando uma animação, diz o que se mexeu na medição descartada', async () => {
    await stillNotice(GOOD);
    await noticeDuringRuns(GOOD, 1, 'lasting');
    expect(await seriousViolationSummaries()).toEqual([
      expect.stringMatching(/^tela-sem-parar: .*\(1 em 10 s\).*strong \(animação\)/),
    ]);
  });

  it('uma violação medida com a tela parada vale mesmo se o prazo acaba numa animação', async () => {
    // A primeira medição, parada, reprova; na segunda começa a animação que passa do prazo.
    await stillNotice(BAD);
    await noticeDuringRuns(BAD, 1, 'lasting', 1);
    expect(await seriousViolationSummaries()).toEqual([expect.stringMatching(/^color-contrast: /)]);
  });

  it('se uma animação ocupa o prazo inteiro, diz que o axe não mediu', async () => {
    await stillNotice(GOOD);
    await browser.execute(() => {
      document
        .querySelector('[data-axe-test] strong')
        ?.animate([{ opacity: 0.3 }, { opacity: 1 }], { duration: 60_000 });
    });
    expect(await seriousViolationSummaries()).toEqual([
      expect.stringMatching(/^animacao-sem-fim: .*em andamento: strong/),
    ]);
  });
});
