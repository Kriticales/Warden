/** O texto copiado do console: as linhas entre as pontas da seleção (SPEC T13). */
import { describe, expect, it } from 'vitest';

import { gameLine } from '../test.fixtures';
import type { ConsoleRow } from './filter';
import { indexOfSeq, textBetween } from './selection';

const rows = (...seqs: number[]): ConsoleRow[] =>
  seqs.map((seq) => ({
    line: gameLine(`linha ${String(seq)}`, { seq, atMs: null, logger: null }),
    level: 'info',
  }));

describe('textBetween', () => {
  it('leva todas as linhas de uma ponta à outra, com as duas pontas', () => {
    expect(textBetween(rows(1, 2, 3, 4, 5), { first: 2, last: 4 })).toBe(
      '[INFO] linha 2\n[INFO] linha 3\n[INFO] linha 4',
    );
  });

  it('com uma ponta fora do console (teto ou filtro), leva o que ainda existe entre elas', () => {
    expect(textBetween(rows(5, 7, 9), { first: 1, last: 8 })).toBe(
      '[INFO] linha 5\n[INFO] linha 7',
    );
    expect(textBetween(rows(5, 7, 9), { first: 1, last: 4 })).toBe('');
  });
});

describe('indexOfSeq', () => {
  it('acha a linha pelo seq, também com buracos do filtro; -1 se ela não está', () => {
    const list = rows(2, 5, 9, 40);
    expect([2, 5, 9, 40].map((seq) => indexOfSeq(list, seq))).toEqual([0, 1, 2, 3]);
    expect([1, 6, 41].map((seq) => indexOfSeq(list, seq))).toEqual([-1, -1, -1]);
    expect(indexOfSeq([], 1)).toBe(-1);
  });
});
