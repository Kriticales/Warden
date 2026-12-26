/**
 * O que cada vista da seção Configs mostra para um arquivo (`paneOf`), a base da guarda, e os
 * grupos da árvore (`groupFiles`).
 */
import { describe, expect, it } from 'vitest';

import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { groupFiles, paneOf } from './model';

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
