import { describe, expect, it } from 'vitest';

import { makeHygieneFinding } from '../../../test/factories';
import { startsUnchecked } from './hygiene';

describe('startsUnchecked: mundos e capturas de tela que estão na pasta', () => {
  it.each(['saves', 'screenshots', 'Saves'])('%s no disco vem desmarcada', (path) => {
    expect(startsUnchecked(makeHygieneFinding({ path, isDir: true }))).toBe(true);
  });

  it.each(['logs', 'config/saves'])('%s vem marcada', (path) => {
    expect(startsUnchecked(makeHygieneFinding({ path, isDir: true }))).toBe(false);
  });

  it.each(['saves', 'saves/Mundo/level.dat'])('%s só no índice vem marcada', (path) => {
    expect(startsUnchecked(makeHygieneFinding({ path, onDisk: false }))).toBe(false);
  });
});
