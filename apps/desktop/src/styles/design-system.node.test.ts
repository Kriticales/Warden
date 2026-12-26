// @vitest-environment node
/**
 * O app usa os arquivos do design system direto de `design/system/` (sem cópia; HANDOFF §1).
 * Aqui se confere que os três gerados (`tokens.css`, `tailwind-theme.css`, `shadcn-theme.css`)
 * estão em dia com `tokens.json`: o gerador roda numa cópia temporária e a saída tem de ser
 * idêntica à versionada. Também confere que o `app.css` importa o que o HANDOFF manda.
 */
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { afterAll, describe, expect, it } from 'vitest';

const SYSTEM = join(import.meta.dirname, '..', '..', '..', '..', 'design', 'system');
const GENERATED = ['tokens.css', 'tailwind-theme.css', 'shadcn-theme.css'];

describe('design system', () => {
  const work = mkdtempSync(join(tmpdir(), 'warden-tokens-'));
  afterAll(() => {
    rmSync(work, { recursive: true, force: true });
  });

  it('os temas gerados batem com tokens.json (rode build-tokens.mjs se falhar)', () => {
    mkdirSync(join(work, 'tools'));
    copyFileSync(join(SYSTEM, 'tokens.json'), join(work, 'tokens.json'));
    copyFileSync(
      join(SYSTEM, 'tools', 'build-tokens.mjs'),
      join(work, 'tools', 'build-tokens.mjs'),
    );
    execFileSync(process.execPath, [join(work, 'tools', 'build-tokens.mjs')], { stdio: 'pipe' });
    for (const file of GENERATED) {
      expect(readFileSync(join(work, file), 'utf8'), file).toBe(
        readFileSync(join(SYSTEM, file), 'utf8'),
      );
    }
  });

  it('app.css importa Tailwind, fontes embutidas, os dois temas e os componentes como camada', () => {
    const css = readFileSync(join(import.meta.dirname, 'app.css'), 'utf8');
    const imports = [...css.matchAll(/@import '([^']+)'(?: layer\((\w+)\))?;/g)].map(
      ([, path, layer]) => `${path ?? ''}${layer ? ` [${layer}]` : ''}`,
    );
    expect(imports).toEqual([
      'tailwindcss',
      '../../../../design/system/fonts/fonts.css',
      '../../../../design/system/tailwind-theme.css',
      '../../../../design/system/shadcn-theme.css',
      '../../../../design/system/components.css [components]',
      './warden.css [components]',
    ]);
  });

  it('fontes só locais (nada baixado da internet)', () => {
    const fonts = readFileSync(join(SYSTEM, 'fonts', 'fonts.css'), 'utf8');
    expect(fonts).not.toMatch(/https?:/);
    expect(fonts.match(/@font-face/g)?.length).toBeGreaterThanOrEqual(12);
  });

  it('o CSS do app não usa cor, raio ou sombra fora dos tokens', () => {
    const css = readFileSync(join(import.meta.dirname, 'warden.css'), 'utf8');
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b/i);
    expect(css).not.toMatch(/rgba?\(/);
    expect(css).not.toMatch(/border-radius/);
    expect(css).not.toMatch(/box-shadow:[^;]*\d+px/);
  });
});

/** O CSS do design system sem os comentários. */
function componentsCss(): string {
  return readFileSync(join(SYSTEM, 'components.css'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
}

describe('painel lateral (dono-2612-5)', () => {
  it('a linha da grade do véu fica limitada à janela, para o corpo do painel rolar por dentro', () => {
    // Sem isto a linha é `auto`: cresce com o conteúdo e o fim do painel sai da janela. O
    // comportamento de verdade é medido no app real (e2e/editor.e2e.ts).
    const rule = /\.scrim--drawer \{([^}]*)\}/.exec(componentsCss())?.[1];
    expect(rule).toContain('grid-template-rows: minmax(0, 1fr);');
  });
});

describe('barras de rolagem (dono-2612-6)', () => {
  const NATIVE = /scrollbar-(?:width|color)|scrollbar(?:Width|Color)/;

  it('o design system desenha a barra com tokens, sem setas e com realce', () => {
    const css = componentsCss();
    const rules = new Map(
      [...css.matchAll(/^(::-webkit-scrollbar[\w:-]*) \{([^}]*)\}/gm)].map(([, name, body]) => [
        name ?? '',
        body ?? '',
      ]),
    );
    expect([...rules.keys()]).toEqual([
      '::-webkit-scrollbar',
      '::-webkit-scrollbar-button',
      '::-webkit-scrollbar-track',
      '::-webkit-scrollbar-corner',
      '::-webkit-scrollbar-thumb',
      '::-webkit-scrollbar-thumb:hover',
      '::-webkit-scrollbar-thumb:active',
    ]);
    expect(rules.get('::-webkit-scrollbar')).toMatch(/width: var\(--.+height: var\(--/);
    expect(rules.get('::-webkit-scrollbar-button')).toContain('display: none');
    for (const state of ['', ':hover', ':active']) {
      expect(rules.get(`::-webkit-scrollbar-thumb${state}`), state).toMatch(
        /background-color: var\(--color-[\w-]+\)/,
      );
    }
    for (const [name, body] of rules) {
      expect(body, name).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|\d(?:px|rem|em)\b/i);
    }
    // No Chromium, as propriedades padrão desligam as regras acima e devolvem as setas do Windows.
    expect(css).not.toMatch(NATIVE);
  });

  it('nenhuma tela redefine a barra', () => {
    const src = join(import.meta.dirname, '..');
    const redefined = readdirSync(src, { recursive: true, encoding: 'utf8' })
      .filter((file) => /\.(?:css|tsx?)$/.test(file) && !/\.test\.tsx?$/.test(file))
      .filter((file) => {
        const text = readFileSync(join(src, file), 'utf8');
        return NATIVE.test(text) || text.includes('::-webkit-scrollbar');
      });
    expect(redefined).toEqual([]);
  });
});
