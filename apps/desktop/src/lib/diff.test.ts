import { describe, expect, it } from 'vitest';

import { diffLines, diffStats, foldContext, MAX_CELLS, splitLines, type DiffLine } from './diff';

/** Reconstrói os dois textos a partir da diferença completa (sem dobras). */
function rebuild(lines: readonly DiffLine[]): { before: string[]; after: string[] } {
  const before: string[] = [];
  const after: string[] = [];
  for (const line of lines) {
    if (line.kind === 'ctx') {
      before.push(line.text);
      after.push(line.text);
    } else if (line.kind === 'del') {
      before.push(line.text);
    } else if (line.kind === 'add') {
      after.push(line.text);
    }
  }
  return { before, after };
}

/** Gerador pseudoaleatório determinístico (mulberry32): o teste é sempre o mesmo. */
function random(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * A maior subsequência comum calculada pela tabela inteira, sem atalhos: a régua do que é a menor
 * diferença, com as removidas antes das adicionadas em cada troca. O começo e o fim iguais dos
 * dois textos ficam inteiros, como em `diffLines`.
 */
function reference(before: readonly string[], after: readonly string[]): string[] {
  const [first] = before;
  if (first !== undefined && first === after[0]) {
    return [`ctx ${first}`, ...reference(before.slice(1), after.slice(1))];
  }
  const last = before.at(-1);
  if (last !== undefined && last === after.at(-1)) {
    return [...reference(before.slice(0, -1), after.slice(0, -1)), `ctx ${last}`];
  }
  const common = Array.from({ length: before.length + 1 }, () =>
    new Array<number>(after.length + 1).fill(0),
  );
  const at = (i: number, j: number) => common[i]?.[j] ?? 0;
  for (let i = before.length - 1; i >= 0; i -= 1) {
    for (let j = after.length - 1; j >= 0; j -= 1) {
      const row = common[i];
      if (!row) continue;
      row[j] = before[i] === after[j] ? at(i + 1, j + 1) + 1 : Math.max(at(i + 1, j), at(i, j + 1));
    }
  }
  const out: string[] = [];
  let i = 0;
  let j = 0;
  while (i < before.length || j < after.length) {
    if (i < before.length && j < after.length && before[i] === after[j]) {
      out.push(`ctx ${before[i] ?? ''}`);
      i += 1;
      j += 1;
    } else if (j === after.length || (i < before.length && at(i + 1, j) >= at(i, j + 1))) {
      out.push(`del ${before[i] ?? ''}`);
      i += 1;
    } else {
      out.push(`add ${after[j] ?? ''}`);
      j += 1;
    }
  }
  return out;
}

/** Um arquivo de `size` linhas, todas diferentes. */
function numberedLines(size: number, prefix = 'linha'): string[] {
  return Array.from({ length: size }, (_, i) => `${prefix} ${String(i + 1)}`);
}

describe('splitLines', () => {
  it('aceita \\n e \\r\\n e ignora a quebra final', () => {
    expect(splitLines('')).toEqual([]);
    expect(splitLines('a\r\nb\n')).toEqual(['a', 'b']);
    expect(splitLines('a\n\nb')).toEqual(['a', '', 'b']);
  });
});

describe('diffLines', () => {
  it('troca de um valor numa config', () => {
    const before = 'a=1\nb=2\nc=3\n';
    const after = 'a=1\nb=5\nc=3\n';
    expect(diffLines(before, after, { context: null })).toEqual([
      { kind: 'ctx', oldNo: 1, newNo: 1, text: 'a=1' },
      { kind: 'del', oldNo: 2, text: 'b=2' },
      { kind: 'add', newNo: 2, text: 'b=5' },
      { kind: 'ctx', oldNo: 3, newNo: 3, text: 'c=3' },
    ]);
  });

  it('textos iguais viram uma dobra só; vazio contra texto é tudo adicionado', () => {
    expect(diffLines('x\ny\nz\nw\nv\n', 'x\ny\nz\nw\nv\n', { context: 1 })).toEqual([
      { kind: 'fold', count: 5 },
    ]);
    expect(diffStats(diffLines('', 'a\nb'))).toEqual({ added: 2, removed: 0 });
    expect(diffStats(diffLines('a\nb', ''))).toEqual({ added: 0, removed: 2 });
  });

  it('dobra o que fica longe das mudanças, mas não dobra uma linha só', () => {
    const before = Array.from({ length: 12 }, (_, i) => `l${String(i)}`).join('\n');
    const after = before.replace('l6', 'L6');
    const folded = diffLines(before, after, { context: 2 });
    expect(folded[0]).toEqual({ kind: 'fold', count: 4 });
    expect(folded.at(-1)).toEqual({ kind: 'fold', count: 3 });
    const single = foldContext(diffLines('a\nb\nc', 'a\nB\nc', { context: null }), 0);
    expect(single.map((line) => line.kind)).toEqual(['ctx', 'del', 'add', 'ctx']);
  });

  it('arquivo grande com duas edições distantes mostra só as linhas que mudaram', () => {
    const before = numberedLines(3_000);
    const after = before.with(9, 'trocada no começo').with(2_899, 'trocada no fim');
    const lines = diffLines(before.join('\n'), after.join('\n'));
    expect(diffStats(lines)).toEqual({ added: 2, removed: 2 });
    expect(lines.filter((line) => line.kind === 'add')).toEqual([
      { kind: 'add', newNo: 10, text: 'trocada no começo' },
      { kind: 'add', newNo: 2_900, text: 'trocada no fim' },
    ]);
  });

  it('arquivo grande com linhas inseridas e removidas longe umas das outras', () => {
    const before = numberedLines(20_000);
    const after = before
      .toSpliced(19_000, 3)
      .toSpliced(10_000, 0, 'nova A', 'nova B')
      .toSpliced(5, 1);
    const lines = diffLines(before.join('\n'), after.join('\n'), { context: null });
    expect(diffStats(lines)).toEqual({ added: 2, removed: 4 });
    expect(rebuild(lines)).toEqual({ before, after });
  });

  it('muitas mudanças em arquivo que cabe na tabela: a diferença continua a menor', () => {
    // 1.900 linhas com uma igual a cada dez: são 3.420 mudanças.
    const before = numberedLines(1_900, 'antes');
    const after = before.map((line, i) => (i % 10 === 5 ? line : `depois ${String(i)}`));
    const lines = diffLines(before.join('\n'), after.join('\n'), { context: null });
    expect(diffStats(lines)).toEqual({ added: 1_710, removed: 1_710 });
    expect(rebuild(lines)).toEqual({ before, after });
  });

  it('acima do limite de comparações continua correto (tudo removido, tudo adicionado)', () => {
    const size = Math.ceil(Math.sqrt(MAX_CELLS)) + 1;
    const before = Array.from({ length: size }, (_, i) => `a${String(i)}`).join('\n');
    const after = Array.from({ length: size }, (_, i) => `b${String(i)}`).join('\n');
    const lines = diffLines(before, after, { context: null });
    expect(diffStats(lines)).toEqual({ added: size, removed: size });
    expect(rebuild(lines)).toEqual({ before: splitLines(before), after: splitLines(after) });
  });

  it('propriedade: 500 pares aleatórios dão a menor diferença, com os dois textos e a numeração certos', () => {
    const next = random(20261004);
    const alphabet = ['a', 'b', 'c', 'd', '', 'chave=1', 'chave=2'];
    const pick = () => alphabet[Math.floor(next() * alphabet.length)] ?? '';
    for (let round = 0; round < 500; round += 1) {
      const before = Array.from({ length: Math.floor(next() * 15) }, pick);
      const after = Array.from({ length: Math.floor(next() * 15) }, pick);
      const lines = diffLines(before.join('\n'), after.join('\n'), { context: null });
      const rebuilt = rebuild(lines);
      expect(rebuilt.before).toEqual(splitLines(before.join('\n')));
      expect(rebuilt.after).toEqual(splitLines(after.join('\n')));
      let oldNo = 0;
      let newNo = 0;
      for (const line of lines) {
        if (line.kind === 'ctx' || line.kind === 'del') {
          oldNo += 1;
          expect(line.oldNo).toBe(oldNo);
        }
        if (line.kind === 'ctx' || line.kind === 'add') {
          newNo += 1;
          expect(line.newNo).toBe(newNo);
        }
      }
      // É a menor diferença, com as mudanças no mesmo lugar e na mesma ordem.
      expect(
        lines.map((line) => (line.kind === 'fold' ? 'fold' : `${line.kind} ${line.text}`)),
      ).toEqual(reference(rebuilt.before, rebuilt.after));
    }
  });
});
