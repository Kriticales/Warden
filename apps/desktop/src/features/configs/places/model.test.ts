/** O que cada vista da seção Configs mostra para um arquivo (`paneOf`), a base da guarda. */
import { describe, expect, it } from 'vitest';

import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { paneOf } from './model';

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
