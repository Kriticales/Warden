/**
 * Ajuda comum dos E2E: rodar o axe-core dentro do WebView e devolver as violações sérias e
 * críticas (QUALITY §4.1).
 *
 * O axe mede o contraste com a opacidade do momento. Um aviso (toast) entrando (`toast-in`) ou
 * saindo (`fade-out`) passa por opacidades intermediárias durante 200 ms, e o texto dele, nesse
 * meio-tempo, reprova em `color-contrast` (com opacidade 0,3 o contraste cai para ~2,5:1). Os
 * avisos duram 6 s e as etapas dos testes rodam em poucos segundos, então às vezes a medição caía
 * bem no meio de uma animação e o teste falhava sem nada errado na tela pronta.
 *
 * Por isso, antes de medir, espera todas as animações e transições finitas terminarem
 * (`document.getAnimations()`); as infinitas, como o pulso do botão Testar, não terminam nunca e
 * ficam como estão. Um aviso também pode aparecer ou começar a sair **durante** a medição (o fim
 * de uma tarefa chega do backend a qualquer momento), e no WebKitGTK ele às vezes escapava da
 * checagem por eventos (`animationstart`) e por `getAnimations()` feita depois do `axe.run`. Então,
 * enquanto o axe roda, um `MutationObserver` olha cada elemento que entrou ou mudou de estado
 * (`class`, `style`, `hidden`, `open`, `data-state`): se ele, algo dentro dele ou em volta dele
 * tem animação ou transição finita, a medição é descartada e refeita depois de tudo parar. O
 * limite é o prazo (`SETTLE_TIMEOUT_MS`), não a contagem: medir leva uma fração de segundo, e uma
 * tela que recebe várias novidades seguidas gastava um número fixo de medições antes de parar. Se
 * a tela não para dentro do prazo, o teste falha dizendo o que se mexeu na última medição; se já
 * havia uma violação medida com a tela parada, falha com ela.
 *
 * Mesmo assim, no WebKitGTK, a entrada de um aviso já escapou de tudo isso (22/12/2026: contraste
 * 3,5:1 num "Ver detalhes" que parado passa). Por isso uma violação só vale se a medição seguinte
 * achar a mesma, nos mesmos elementos: a da animação some, a de verdade fica.
 *
 * Nenhuma regra é desligada e nenhum elemento é excluído: o que está errado na tela parada
 * continua reprovando (`axe.e2e.ts` prova os dois lados).
 */
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

import { browser } from '@wdio/globals';

const require = createRequire(import.meta.url);
const AXE_SOURCE = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');

/** Quanto esperar, no total, a tela parar: as animações e as medições descartadas. */
const SETTLE_TIMEOUT_MS = 10_000;

export interface AxeViolation {
  id: string;
  impact: string | null;
  help: string;
  nodes: { target: string[] }[];
}

/** As violações sérias e críticas da tela, medida sem animação em andamento. */
export async function seriousViolations(): Promise<AxeViolation[]> {
  await browser.execute(AXE_SOURCE);
  const violations = await browser.execute(async (timeoutMs: number) => {
    const { axe } = window as unknown as {
      axe: { run: (options: object) => Promise<{ violations: AxeViolation[] }> };
    };
    const deadline = performance.now() + timeoutMs;
    const finite = (animation: Animation) =>
      animation.effect?.getComputedTiming().endTime !== Infinity;
    const running = () =>
      document
        .getAnimations()
        .filter((animation) => animation.playState === 'running' && finite(animation));
    // Um seletor curto do elemento, para o erro dizer o que se mexeu.
    const nameOf = (element: Element): string =>
      [
        element.localName,
        element.id && `#${element.id}`,
        ...Array.from(element.classList, (item) => `.${item}`),
      ].join('');
    const targetName = (animation: Animation): string => {
      const { effect } = animation;
      return effect instanceof KeyframeEffect && effect.target
        ? nameOf(effect.target)
        : 'elemento desconhecido';
    };
    // Espera as animações finitas em andamento; as que começarem enquanto isso também.
    const settle = async (): Promise<boolean> => {
      for (;;) {
        const pending = running();
        if (pending.length === 0) return true;
        const left = deadline - performance.now();
        if (left <= 0) return false;
        await Promise.race([
          Promise.allSettled(pending.map((animation) => animation.finished)),
          new Promise((done) => setTimeout(done, left)),
        ]);
      }
    };
    const seconds = (list: string) => list.split(',').some((value) => Number.parseFloat(value) > 0);
    // O elemento se mexe: tem animação (CSS ou Web Animations) ou transição finita.
    const moves = (element: Element): boolean => {
      if (element.getAnimations().some(finite)) return true;
      const style = getComputedStyle(element);
      const animated =
        style.animationName !== '' &&
        style.animationName.split(',').some((name) => name.trim() !== 'none') &&
        !style.animationIterationCount.includes('infinite') &&
        seconds(style.animationDuration);
      return animated || seconds(style.transitionDuration);
    };
    // O que entrou ou mudou de estado: ele, o que está dentro e o que está em volta. Devolve o
    // que se mexe, ou `null` se nada disso se mexe.
    const mover = (element: Element): string | null => {
      if (!element.isConnected) return 'já saiu da tela';
      const animation = element.getAnimations({ subtree: true }).find(finite);
      if (animation) return `animação em ${targetName(animation)}`;
      for (let node: Element | null = element; node; node = node.parentElement) {
        if (moves(node)) return `animação ou transição declarada em ${nameOf(node)}`;
      }
      const inside = Array.from(element.querySelectorAll('*')).find(moves);
      return inside ? `animação ou transição declarada em ${nameOf(inside)}` : null;
    };
    const result = (id: string, help: string): AxeViolation[] => [
      { id, impact: 'critical', help, nodes: [] },
    ];
    try {
      // A última medição com a tela parada que reprovou, à espera da confirmação.
      const last = { key: '', violations: [] as AxeViolation[] };
      // A primeira coisa que se mexeu na última medição descartada.
      let lastMove = '';
      let runs = 0;
      do {
        if (!(await settle())) {
          // O prazo acabou à espera de uma animação, mas já houve medição: o fim comum responde.
          if (runs > 0) break;
          return result(
            'animacao-sem-fim',
            `as animações não terminaram em ${String(timeoutMs / 1000)} s; o axe não mediu ` +
              `(em andamento: ${running().map(targetName).join(', ')})`,
          );
        }
        runs += 1;
        const changed = { by: '' };
        const mark = (what: string) => {
          changed.by ||= what;
        };
        const onAnimation = (event: Event) => {
          const { target } = event;
          mark(`${target instanceof Element ? nameOf(target) : 'documento'} (${event.type})`);
        };
        const markIfMoves = (element: Element, how: string) => {
          const what = mover(element);
          if (what !== null) mark(`${nameOf(element)} (${how}; ${what})`);
        };
        const check = (records: MutationRecord[]) => {
          for (const record of records) {
            if (changed.by !== '') return;
            if (record.type === 'childList') {
              for (const node of record.addedNodes) {
                if (node instanceof Element) markIfMoves(node, 'entrou');
              }
            } else if (record.target instanceof Element) {
              markIfMoves(record.target, `mudou ${String(record.attributeName)}`);
            }
          }
        };
        const observer = new MutationObserver(check);
        observer.observe(document.documentElement, {
          subtree: true,
          childList: true,
          attributes: true,
          attributeFilter: ['class', 'style', 'hidden', 'open', 'data-state'],
        });
        const before = new Set(document.getAnimations());
        document.addEventListener('animationstart', onAnimation, true);
        document.addEventListener('transitionrun', onAnimation, true);
        try {
          const { violations } = await axe.run({ resultTypes: ['violations'] });
          check(observer.takeRecords());
          const moving =
            document
              .getAnimations()
              .find((animation) => !before.has(animation) && finite(animation)) ?? running()[0];
          if (moving) mark(`${targetName(moving)} (animação)`);
          if (changed.by !== '') {
            lastMove = changed.by;
          } else {
            if (violations.length === 0) return violations;
            const key = JSON.stringify(
              violations.map(({ id, nodes }) => [id, nodes.map((node) => node.target)]),
            );
            if (last.key === key) return violations;
            Object.assign(last, { key, violations });
          }
        } finally {
          observer.disconnect();
          document.removeEventListener('animationstart', onAnimation, true);
          document.removeEventListener('transitionrun', onAnimation, true);
        }
      } while (performance.now() < deadline);
      // O prazo acabou, numa medição ou à espera de uma animação. Reprovou parada e não deu tempo
      // de confirmar: fica reprovada.
      if (last.key !== '') return last.violations;
      return result(
        'tela-sem-parar',
        `a tela se mexeu durante todas as medições (${String(runs)} em ` +
          `${String(timeoutMs / 1000)} s); o axe não mediu. Na última: ${lastMove}`,
      );
    } catch {
      return result('axe-falhou', 'o axe não rodou');
    }
  }, SETTLE_TIMEOUT_MS);
  return violations.filter(
    (violation) => violation.impact === 'serious' || violation.impact === 'critical',
  );
}

/** As mesmas violações, como `regra: ajuda`, para comparar com `[]` e ler no erro. */
export async function seriousViolationSummaries(): Promise<string[]> {
  return (await seriousViolations()).map((violation) => `${violation.id}: ${violation.help}`);
}
