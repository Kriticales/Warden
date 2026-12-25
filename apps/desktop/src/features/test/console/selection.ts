/**
 * Seleção de texto no console virtualizado (SPEC T13, "copiar seleção"). Só as linhas perto da
 * tela existem no DOM; por isso a seleção é guardada pelas linhas das pontas (`seq`) e o texto
 * sai de todas as linhas entre elas, não das que estão desenhadas.
 */
import { consoleLineAsText } from '../text';
import type { ConsoleRow } from './filter';

/** `seq` da primeira e da última linha da seleção, de cima para baixo. */
export interface SelectionEnds {
  first: number;
  last: number;
}

/** A seleção do documento, se ela não está vazia. */
function currentRange(): { selection: Selection; range: Range } | null {
  const selection = document.getSelection();
  if (!selection || selection.rangeCount === 0 || selection.isCollapsed) {
    return null;
  }
  return { selection, range: selection.getRangeAt(0) };
}

function closest(node: Node, selector: string): HTMLElement | null {
  const element = node instanceof Element ? node : node.parentElement;
  return element?.closest<HTMLElement>(selector) ?? null;
}

/** A seleção atual está dentro do log? */
export function selectionInside(logElement: HTMLElement | null): boolean {
  const current = currentRange();
  return (
    logElement !== null &&
    current !== null &&
    current.selection.toString() !== '' &&
    logElement.contains(current.range.commonAncestorContainer)
  );
}

/**
 * As linhas das pontas da seleção, ou `null` se nenhuma linha do log está selecionada.
 *
 * Quando a linha de uma ponta sai do DOM (descartada no teto ou escondida pelo filtro), o
 * navegador leva a ponta para o elemento que guarda as linhas; `previous`, as pontas de antes,
 * diz então onde a seleção começava ou acabava. Sem isso, vale a primeira ou a última linha
 * selecionada que está no DOM.
 */
export function selectionEnds(
  logElement: HTMLElement | null,
  previous: SelectionEnds | null,
): SelectionEnds | null {
  const current = currentRange();
  if (!logElement || !current) {
    return null;
  }
  const { selection, range } = current;
  const mounted = [...logElement.querySelectorAll<HTMLElement>('[data-seq]')];
  const inside = mounted.filter((node) => selection.containsNode(node, true)).map(seqOf);
  const seqAt = (node: Node): number | undefined => {
    const line = closest(node, '[data-seq]');
    return line && logElement.contains(line) ? seqOf(line) : undefined;
  };
  const gone = (seq: number | undefined): number | undefined =>
    mounted.some((node) => seqOf(node) === seq) ? undefined : seq;
  const first = seqAt(range.startContainer) ?? gone(previous?.first) ?? inside.at(0);
  const last = seqAt(range.endContainer) ?? gone(previous?.last) ?? inside.at(-1);
  return first === undefined || last === undefined ? null : { first, last };
}

function seqOf(line: HTMLElement): number {
  return Number(line.dataset.seq);
}

/** A posição da linha `seq` em `rows` (em ordem de `seq`), ou `-1`. */
export function indexOfSeq(rows: readonly ConsoleRow[], seq: number): number {
  let low = 0;
  let high = rows.length - 1;
  while (low <= high) {
    const middle = (low + high) >>> 1;
    const found = rows[middle]?.line.seq ?? Number.NaN;
    if (found === seq) return middle;
    if (found < seq) low = middle + 1;
    else high = middle - 1;
  }
  return -1;
}

/**
 * As linhas inteiras de uma ponta à outra ("14:20:05 [INFO] [origem] mensagem"), uma por linha.
 * Uma ponta que já saiu do console não atrapalha: vai o que ainda existe entre as duas.
 */
export function textBetween(rows: readonly ConsoleRow[], { first, last }: SelectionEnds): string {
  return rows
    .filter(({ line }) => line.seq >= first && line.seq <= last)
    .map(({ line }) => consoleLineAsText(line))
    .join('\n');
}

/**
 * O texto da seleção dentro do log. Dentro de uma mensagem só, o trecho selecionado; pegando
 * mais de uma coluna ou linha, as linhas inteiras, porque as colunas coladas pelo navegador
 * ficariam ilegíveis.
 */
export function selectedText(
  logElement: HTMLElement,
  rows: readonly ConsoleRow[],
  previous: SelectionEnds | null,
): string {
  const current = currentRange();
  if (!current) {
    return '';
  }
  const raw = current.selection.toString();
  if (closest(current.range.commonAncestorContainer, '.console__msg')) {
    return raw;
  }
  const ends = selectionEnds(logElement, previous);
  const text = ends ? textBetween(rows, ends) : '';
  return text === '' ? raw : text;
}
