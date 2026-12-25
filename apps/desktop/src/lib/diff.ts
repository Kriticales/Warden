/**
 * Diferença linha a linha entre dois textos, de um trecho de config a um arquivo inteiro: o
 * `DiffView` (a conferência antes de salvar) e as linhas marcadas no editor e no Comparar.
 *
 * Algoritmo: tira o começo e o fim iguais e procura no meio a menor diferença. O de Myers
 * ("An O(ND) Difference Algorithm and Its Variations", 1986) custa pelo número de mudanças, não
 * pelo tamanho do arquivo. Com mais de `MAX_EDITS` mudanças, vale a tabela da maior subsequência
 * comum (LCS), que dá a mesma resposta; acima de `MAX_CELLS` comparações o meio vira "tudo
 * removido, tudo adicionado" (correto, só menos enxuto), para nunca travar a interface.
 */

/** Uma linha da diferença. Números começam em 1. */
export type DiffLine =
  | { kind: 'ctx'; oldNo: number; newNo: number; text: string }
  | { kind: 'del'; oldNo: number; text: string }
  | { kind: 'add'; newNo: number; text: string }
  /** Trecho igual escondido. */
  | { kind: 'fold'; count: number };

/** Limite de comparações da LCS (linhas do meio do antigo × do novo). */
export const MAX_CELLS = 4_000_000;

/** Limite de mudanças do Myers: o histórico dele cresce com o quadrado delas (aqui, 8 MB). */
const MAX_EDITS = 2_000;

/** Quebra em linhas (`\r\n` ou `\n`); um texto vazio não tem linhas. */
export function splitLines(text: string): string[] {
  if (text === '') {
    return [];
  }
  const lines = text.split(/\r?\n/);
  if (lines.at(-1) === '') {
    lines.pop();
  }
  return lines;
}

interface Op {
  kind: 'ctx' | 'del' | 'add';
  text: string;
}

/** Um número por linha diferente: comparar números não depende do tamanho das linhas. */
function lineIds(a: readonly string[], b: readonly string[]): [Uint32Array, Uint32Array] {
  const ids = new Map<string, number>();
  const idOf = (line: string) => {
    const known = ids.get(line);
    if (known !== undefined) return known;
    ids.set(line, ids.size);
    return ids.size - 1;
  };
  return [Uint32Array.from(a, idOf), Uint32Array.from(b, idOf)];
}

/**
 * Diz se, em `a[i..]` × `b[j..]`, tirar `a[i]` faz parte da menor diferença (senão, é pôr `b[j]`).
 * `middleOps` pergunta uma vez por mudança, na ordem.
 */
type RemovesFirst = (i: number, j: number) => boolean;

/**
 * Myers, do fim para o começo. `reach[d][(k + d) / 2]` é quantas linhas do fim de `a` dá para
 * cobrir com `d` mudanças na diagonal `k` (linhas do fim de `a` menos as de `b`). Quem cobre `u`
 * linhas com `d` mudanças cobre qualquer número menor na mesma diagonal com `d` ou menos.
 * `null` com mais de `MAX_EDITS` mudanças.
 */
function myers(a: Uint32Array, b: Uint32Array): RemovesFirst | null {
  const n = a.length;
  const m = b.length;
  const reach: Uint32Array[] = [];
  let found = false;
  for (let d = 0; !found; d += 1) {
    if (d > MAX_EDITS) return null;
    const previous = reach[d - 1];
    const current = new Uint32Array(d + 1);
    for (let t = 0; t <= d; t += 1) {
      const k = 2 * t - d;
      // Mais uma linha de `a` (vindo de k - 1) ou mais uma de `b` (vindo de k + 1).
      let u = Math.max(t > 0 ? (previous?.[t - 1] ?? 0) + 1 : 0, previous?.[t] ?? 0);
      while (u < n && u - k < m && a[n - 1 - u] === b[m - 1 - (u - k)]) u += 1;
      current[t] = u;
      if (k === n - m && u >= n) found = true;
    }
    reach.push(current);
  }
  // Mudanças que faltam a partir de (i, j); o caminho gasta uma a cada linha tirada ou posta.
  let left = reach.length - 1;
  return (i, j) => {
    left -= 1;
    const u = n - i - 1;
    const k = u - (m - j);
    return Math.abs(k) <= left && u <= (reach[left]?.[(k + left) / 2] ?? 0);
  };
}

/** Tabela da maior subsequência comum; `null` acima de `MAX_CELLS`. */
function lcsTable(a: Uint32Array, b: Uint32Array): RemovesFirst | null {
  const n = a.length;
  const m = b.length;
  if (n * m > MAX_CELLS) {
    return null;
  }
  // lcs[i * (m + 1) + j] = tamanho da LCS de a[i..] e b[j..].
  const width = m + 1;
  const lcs = new Uint32Array((n + 1) * width);
  for (let i = n - 1; i >= 0; i -= 1) {
    for (let j = m - 1; j >= 0; j -= 1) {
      lcs[i * width + j] =
        a[i] === b[j]
          ? (lcs[(i + 1) * width + j + 1] ?? 0) + 1
          : Math.max(lcs[(i + 1) * width + j] ?? 0, lcs[i * width + j + 1] ?? 0);
    }
  }
  return (i, j) => (lcs[(i + 1) * width + j] ?? 0) >= (lcs[i * width + j + 1] ?? 0);
}

function middleOps(a: readonly string[], b: readonly string[]): Op[] {
  const n = a.length;
  const m = b.length;
  const ops: Op[] = [];
  let i = 0;
  let j = 0;
  if (n > 0 && m > 0) {
    const [idsA, idsB] = lineIds(a, b);
    const removesFirst = myers(idsA, idsB) ?? lcsTable(idsA, idsB);
    while (removesFirst && i < n && j < m) {
      if (idsA[i] === idsB[j]) {
        ops.push({ kind: 'ctx', text: a[i] ?? '' });
        i += 1;
        j += 1;
      } else if (removesFirst(i, j)) {
        ops.push({ kind: 'del', text: a[i] ?? '' });
        i += 1;
      } else {
        ops.push({ kind: 'add', text: b[j] ?? '' });
        j += 1;
      }
    }
  }
  for (; i < n; i += 1) ops.push({ kind: 'del', text: a[i] ?? '' });
  for (; j < m; j += 1) ops.push({ kind: 'add', text: b[j] ?? '' });
  return ops;
}

function numbered(ops: readonly Op[]): Exclude<DiffLine, { kind: 'fold' }>[] {
  let oldNo = 0;
  let newNo = 0;
  return ops.map((op) => {
    switch (op.kind) {
      case 'ctx':
        oldNo += 1;
        newNo += 1;
        return { kind: 'ctx', oldNo, newNo, text: op.text };
      case 'del':
        oldNo += 1;
        return { kind: 'del', oldNo, text: op.text };
      case 'add':
        newNo += 1;
        return { kind: 'add', newNo, text: op.text };
    }
  });
}

/**
 * Esconde as linhas iguais que estão a mais de `context` linhas de uma mudança. Um trecho
 * escondido de uma linha só não vale a dobra: a linha fica visível.
 */
export function foldContext(lines: readonly DiffLine[], context: number): DiffLine[] {
  const changed = lines.map((line) => line.kind === 'add' || line.kind === 'del');
  const keep = lines.map((_, index) => {
    for (let k = Math.max(0, index - context); k <= index + context && k < lines.length; k += 1) {
      if (changed[k]) return true;
    }
    return false;
  });
  const out: DiffLine[] = [];
  let index = 0;
  while (index < lines.length) {
    if (keep[index]) {
      const line = lines[index];
      if (line) out.push(line);
      index += 1;
      continue;
    }
    let end = index;
    while (end < lines.length && !keep[end]) end += 1;
    const count = end - index;
    if (count === 1) {
      const line = lines[index];
      if (line) out.push(line);
    } else {
      out.push({ kind: 'fold', count });
    }
    index = end;
  }
  return out;
}

/** Opções de `diffLines`. */
export interface DiffOptions {
  /** Linhas iguais mostradas em volta de cada mudança; `null` mostra tudo. Padrão: 3. */
  context?: number | null;
}

/** Diferença entre `before` e `after`, linha a linha. */
export function diffLines(before: string, after: string, options: DiffOptions = {}): DiffLine[] {
  const a = splitLines(before);
  const b = splitLines(after);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA -= 1;
    endB -= 1;
  }
  const ops: Op[] = [
    ...a.slice(0, start).map((text): Op => ({ kind: 'ctx', text })),
    ...middleOps(a.slice(start, endA), b.slice(start, endB)),
    ...a.slice(endA).map((text): Op => ({ kind: 'ctx', text })),
  ];
  const lines = numbered(ops);
  const context = options.context === undefined ? 3 : options.context;
  return context === null ? lines : foldContext(lines, context);
}

/** Quantas linhas foram adicionadas e removidas. */
export function diffStats(lines: readonly DiffLine[]): { added: number; removed: number } {
  let added = 0;
  let removed = 0;
  for (const line of lines) {
    if (line.kind === 'add') added += 1;
    if (line.kind === 'del') removed += 1;
  }
  return { added, removed };
}
