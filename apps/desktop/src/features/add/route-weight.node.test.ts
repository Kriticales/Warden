// @vitest-environment node
/**
 * Guarda do carregamento inicial: a rota Adicionar é lida na abertura do app (o `validateSearch`
 * não vai para o pedaço carregado sob demanda), então ela só pode usar da página Adicionar o
 * componente, que o `autoCodeSplitting` separa. Qualquer outro valor importado do `AddPanel`
 * traz a página inteira e o leitor de Markdown para toda abertura.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

const ROUTE = join(import.meta.dirname, '../../routes/packs/$packId/adicionar.tsx');

/** Os imports que existem ao rodar (sem os `import type`): módulo → nomes. */
function runtimeImports(code: string): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const [, names = '', from = ''] of code.matchAll(
    /^import (?!type\b)([^;]*?) from '([^']+)';/gm,
  )) {
    found.set(
      from.split('/').at(-1) ?? from,
      names
        .replace(/[{}]/g, '')
        .split(',')
        .map((name) => name.trim())
        .filter((name) => name !== '' && !name.startsWith('type ')),
    );
  }
  return found;
}

describe('peso da rota Adicionar', () => {
  it('a rota só pega do AddPanel o componente; o resto vem de um módulo sem dependências', () => {
    const route = readFileSync(ROUTE, 'utf8');
    const imports = runtimeImports(route);
    expect(imports.get('AddPanel')).toEqual(['AddPanel']);
    expect([...imports.keys()].sort()).toEqual(['AddPanel', 'kinds', 'react-router']);
    // O componente só aparece dentro de `AddRoute`, a parte que carrega sob demanda.
    const eager = route.slice(0, route.indexOf('function AddRoute'));
    expect(eager).not.toContain('<AddPanel');
    const kinds = readFileSync(join(import.meta.dirname, 'kinds.ts'), 'utf8');
    expect([...runtimeImports(kinds).keys()]).toEqual([]);
  });
});
