/**
 * O que cada vista da seção Configs mostra para um arquivo (`paneOf`), a base da guarda, e os
 * grupos da árvore (`groupFiles`).
 */
import { describe, expect, it } from 'vitest';

import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { canMarkPersonal, groupFiles, hasNoEditor, paneOf } from './model';

function placed(place: PlacedConfig['place'], inPack: boolean, inTest: boolean): PlacedConfig {
  return {
    path: 'config/a.toml',
    place,
    inPack,
    inTest,
    size: 1,
    modifiedAtMs: 1,
    binary: false,
    differs: false,
    differences: 0,
    byKey: true,
    bringable: true,
    removable: true,
    packOnly: false,
  };
}

describe('paneOf', () => {
  it.each([
    {
      caso: 'nos dois lados',
      file: placed('pack', true, true),
      panes: ['pack', 'instance', 'sideBySide'],
    },
    { caso: 'só no pack', file: placed('pack', true, false), panes: ['pack', 'pack', 'pack'] },
    {
      caso: 'só no teste',
      file: placed('test', false, true),
      panes: ['pack', 'instance', 'instance'],
    },
    {
      caso: 'pessoal nos dois',
      file: placed('personal', true, true),
      panes: ['pack', 'instance', 'instance'],
    },
    {
      caso: 'pessoal só com a cópia guardada',
      file: placed('personal', false, false),
      panes: [null, null, null],
    },
    { caso: 'fora da lista', file: undefined, panes: [null, null, null] },
  ])('arquivo $caso: Do pack, Do teste local e Comparar', ({ file, panes }) => {
    expect([
      paneOf('pack', file, true),
      paneOf('test', file, true),
      paneOf('compare', file, true),
    ]).toEqual(panes);
  });

  it('sem teste local, só Do pack abre o arquivo', () => {
    const file = placed('pack', true, false);
    expect(paneOf('pack', file, false)).toBe('pack');
    expect(paneOf('test', file, false)).toBeNull();
    expect(paneOf('compare', file, false)).toBeNull();
  });
});

describe('groupFiles', () => {
  const files = [
    placed('pack', true, false),
    placed('test', false, true),
    placed('personal', false, false),
  ];
  const sizes = (view: 'pack' | 'test' | 'compare', testAvailable: boolean) => {
    const { pack, test, personal } = groupFiles(files, view, testAvailable);
    return [pack.length, test.length, personal.length];
  };

  it('Do pack só mostra as pessoais enquanto não há teste local (ADR-0171)', () => {
    expect(sizes('pack', true)).toEqual([1, 0, 0]);
    expect(sizes('pack', false)).toEqual([1, 0, 1]);
  });

  it('Do teste local e Comparar mostram os três grupos', () => {
    expect(sizes('test', true)).toEqual([1, 1, 1]);
    expect(sizes('compare', true)).toEqual([1, 1, 1]);
  });
});

describe('o que só a lista do pack mostra (pa-29)', () => {
  const only = (place: PlacedConfig['place'], inPack: boolean, inTest: boolean) => ({
    ...placed(place, inPack, inTest),
    removable: false,
    packOnly: true,
  });

  it('pessoal fora do pack não abre em vista nenhuma, com e sem a cópia no teste', () => {
    for (const inTest of [false, true]) {
      const file = only('personal', false, inTest);
      expect(hasNoEditor(file)).toBe(true);
      expect(paneOf('pack', file, true)).toBeNull();
      expect(paneOf('test', file, true)).toBeNull();
      expect(paneOf('compare', file, true)).toBeNull();
    }
    // Ainda no pack, abre pelo pack.
    expect(paneOf('test', only('personal', true, false), true)).toBe('pack');
  });

  it('só dá para marcar como pessoal o que é do teste ou pode sair do pack', () => {
    expect(canMarkPersonal(placed('test', false, true))).toBe(true);
    expect(canMarkPersonal(placed('pack', true, true))).toBe(true);
    expect(canMarkPersonal(only('pack', true, false))).toBe(false);
    expect(canMarkPersonal(placed('personal', false, true))).toBe(false);
  });
});
