// @vitest-environment node
/**
 * Guarda da CA-T06-05 (docs/DESEMPENHO.md): nenhum CSS do app usa `:has(…)` seguido do seletor
 * universal (`.pai:has(.x) > *`). Com ele, o Chromium não sabe quais descendentes o `:has()`
 * pode mudar e, a cada elemento que entra ou sai de `.pai`, refaz o estilo de tudo o que está
 * dentro. Na área principal do pack isso era a tela inteira (~6.000 elementos) a cada linha nova
 * da lista de Mods. O que depende da tela aberta vai numa classe do `<main>` (`mainClass`).
 */
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

const SRC = join(import.meta.dirname, '..');
const SYSTEM = join(SRC, '..', '..', '..', 'design', 'system');

function cssFiles(dir: string): string[] {
  return readdirSync(dir, { recursive: true, encoding: 'utf8' })
    .filter((path) => path.endsWith('.css'))
    .map((path) => join(dir, path));
}

/** Os seletores com `:has(…)` que depois dele chegam a um `*`. */
function universalAfterHas(css: string): string[] {
  const selectors = css
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split(/[{};]/)
    .filter((text) => text.includes(':has('));
  return selectors
    .map((text) => text.trim())
    .filter((selector) => {
      // Tira o que está entre parênteses, de dentro para fora, para olhar só o que vem depois.
      let outside = selector.replaceAll(':has(', ':HAS(');
      while (/\([^()]*\)/.test(outside)) outside = outside.replace(/\([^()]*\)/g, '');
      return outside.split(',').some((part) => /:HAS.*[\s>+~]\*/.test(part));
    });
}

describe(':has() no CSS do app', () => {
  it('acha o seletor que deixava a lista de Mods lenta e aceita os outros', () => {
    expect(universalAfterHas('.a .b:has(.x) > * { flex: 1 }')).toHaveLength(1);
    expect(universalAfterHas('.b:has(> .x:not(.y)) * { flex: 1 }')).toHaveLength(1);
    expect(universalAfterHas('.b:has(> *) { flex: 1 } .b:has(.x) .c { flex: 1 }')).toEqual([]);
    expect(universalAfterHas('.a > *, .b:has(.x) { flex: 1 }')).toEqual([]);
  });

  it('nenhum arquivo usa :has(…) seguido de *', () => {
    const files = [...cssFiles(SRC), ...cssFiles(SYSTEM)];
    expect(files.length).toBeGreaterThan(5);
    const found = files.flatMap((file) =>
      universalAfterHas(readFileSync(file, 'utf8')).map((selector) => `${file}: ${selector}`),
    );
    expect(found).toEqual([]);
  });
});
