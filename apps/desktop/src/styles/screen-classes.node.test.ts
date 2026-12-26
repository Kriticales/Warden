// @vitest-environment node
/**
 * Guarda contra nome de classe repetido (achado dono-2612-1): o CSS das telas é global e vale para
 * o app inteiro, e como fica fora da camada `components` ele ganha do design system, seja qual for
 * o seletor. A lista de chaves das Configs chamava-se `.dlist`, como a lista de descoberta do
 * design system, e desmontou a aba Modpacks. Aqui, a folha de uma tela não pode ter regra feita só
 * de classes do design system; para ajustar um componente, o seletor precisa de uma classe da
 * própria tela (`.side .segmented--full button`, `.tile.kit__icon svg`).
 *
 * `styles/warden.css` fica de fora: é a parte do app no design system, na mesma camada dele.
 */
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

const SRC = join(import.meta.dirname, '..');
const COMPONENTS = join(SRC, '..', '..', '..', 'design', 'system', 'components.css');

/**
 * Telas que ajustam de propósito o próprio componente do design system (o mesmo elemento, com o
 * mesmo papel): `arquivo → { bloco: motivo }`. O bloco é a primeira classe do seletor, sem o
 * `__elemento` nem o `--modificador`. Nome repetido por engano não entra aqui: renomeie na tela.
 */
const ON_PURPOSE: Record<string, Record<string, string>> = {
  'features/pack-editor/editor.css': {
    testbtn: 'o botão Testar do pack, parado: só repete o que o design system já diz',
    modrow: 'a linha de mod só existe na lista de Mods, que é desta tela',
    drawer: 'medidas do painel lateral (coluna dos rótulos e respiro no fim), em todos os painéis',
    secmenu: 'o menu de seções só existe no pack; a seção indisponível é um botão, não um link',
  },
  'features/updates/updates.css': {
    modrow: 'a versão nova dentro da linha de mod, com o botão Atualizar ao lado',
  },
  'features/packs/packs.css': {
    content: 'só a área que tem o convite no meio, para ele ficar no centro da altura',
  },
  'features/add/common/add.css': {
    gallery: 'a galeria mostra imagens de verdade; o design system só previa o desenho em SVG',
  },
  'features/add/dependencies/dependencies.css': {
    dialog: 'o diálogo do tamanho `xl` só é usado por Adicionar itens (ADR-0068)',
  },
  'features/configs/scripts/scripts.css': {
    scripterr: 'o painel de erros dos scripts só existe aqui; falta nele só o foco do teclado',
  },
  'features/diagnostics/ai/sculk.css': {
    composer: 'o campo de pergunta só existe no Sensor Sculk, com o desenho novo da tela',
  },
  'features/pack-editor/graph/graph.css': {
    graph: 'o grafo só existe no modo Grafo; ajustes da versão React (topo do arquivo)',
    gcenter: 'o nó do centro do grafo é um botão na versão React',
  },
};

/** Os seletores de um CSS, um por item (sem comentários, textos entre aspas nem regras `@`). */
function selectorsOf(css: string): string[] {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, '').replace(/"[^"]*"|'[^']*'/g, '""');
  return [...clean.matchAll(/([^{};]+)\{/g)]
    .map(([, prelude]) => (prelude ?? '').trim())
    .filter((prelude) => !prelude.startsWith('@'))
    .flatMap(splitList);
}

/** Separa `.a, .b:is(.c, .d)` nas vírgulas de fora dos parênteses. */
function splitList(prelude: string): string[] {
  const parts = [''];
  let depth = 0;
  for (const char of prelude) {
    if (char === '(') depth += 1;
    if (char === ')') depth -= 1;
    if (char === ',' && depth === 0) parts.push('');
    else parts.push((parts.pop() ?? '') + char);
  }
  return parts.map((part) => part.trim());
}

function classesOf(selector: string): string[] {
  return [...selector.matchAll(/\.([a-z_][\w-]*)/gi)].map(([, name]) => name ?? '');
}

/** Os seletores feitos só de classes do design system: valem para o componente no app inteiro. */
function redefinitions(css: string, system: ReadonlySet<string>): string[] {
  return selectorsOf(css).filter((selector) => {
    // `.dlist:not(.minha)` continua sendo a `.dlist` do app inteiro.
    const classes = classesOf(selector.replace(/:not\([^()]*\)/g, ''));
    return classes.length > 0 && classes.every((name) => system.has(name));
  });
}

function blockOf(selector: string): string {
  return (classesOf(selector)[0] ?? '').replace(/(?:__|--).*$/, '');
}

describe('classes das telas', () => {
  const system = new Set(selectorsOf(readFileSync(COMPONENTS, 'utf8')).flatMap(classesOf));
  const found = readdirSync(SRC, { recursive: true, encoding: 'utf8' })
    .map((path) => path.replaceAll('\\', '/'))
    .filter((path) => path.endsWith('.css') && !path.startsWith('styles/'))
    .flatMap((file) =>
      redefinitions(readFileSync(join(SRC, file), 'utf8'), system).map((selector) => ({
        file,
        selector,
        block: blockOf(selector),
      })),
    );

  it('acha o componente redefinido e aceita o ajuste dentro da tela', () => {
    const names = new Set(['dlist', 'drow', 'segmented--full', 'tile']);
    const css = `
      /* .dlist { } */
      .dlist { gap: 0 }
      @media (max-width: 1px) { .dlist li, .tela .drow { gap: 0 } }
      ul.dlist > li:not(.tela__item) { gap: 0 }
      .side .segmented--full button, .tile.kit__icon svg, .dlist .tela__nome { gap: 0 }
      .dlist__k, .drow:has(.tela__nome), li { background: url("a.dlist{") }
    `;
    expect(redefinitions(css, names)).toEqual([
      '.dlist',
      '.dlist li',
      'ul.dlist > li:not(.tela__item)',
    ]);
  });

  it('nenhuma tela redefine um componente do design system para o app inteiro', () => {
    expect(system.has('dlist')).toBe(true);
    const leaks = found
      .filter(({ file, block }) => ON_PURPOSE[file]?.[block] === undefined)
      .map(({ file, selector }) => `${file}: ${selector}`);
    expect(leaks).toEqual([]);
  });

  it('toda exceção ainda tem uma regra que precisa dela', () => {
    const used = new Set(found.map(({ file, block }) => `${file}: ${block}`));
    const unused = Object.entries(ON_PURPOSE)
      .flatMap(([file, blocks]) => Object.keys(blocks).map((block) => `${file}: ${block}`))
      .filter((exception) => !used.has(exception));
    expect(unused).toEqual([]);
  });
});
