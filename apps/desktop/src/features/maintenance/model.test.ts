import { describe, expect, it } from 'vitest';

import {
  ABANDONED,
  BORDERS,
  CLUMPS,
  CREATE,
  makeMaintenanceItem,
  makeMaintenanceReport,
  NO_LATEST,
  STALE,
  XAERO,
} from './maintenance.fixtures';
import { checkedAt, elapsed, inGroup, markedItems, unmaintainedPaths } from './model';

describe('manutenção: lógica', () => {
  const report = makeMaintenanceReport([
    makeMaintenanceItem(CLUMPS, ABANDONED, { checkedAtMs: 20 }),
    makeMaintenanceItem(BORDERS, STALE, { ignored: true, checkedAtMs: 10 }),
    makeMaintenanceItem(CREATE, NO_LATEST),
    makeMaintenanceItem(XAERO, null, { checkedAtMs: null }),
  ]);

  it('o filtro leva toda situação não ignorada; a marca, só o que pede atenção', () => {
    expect([...unmaintainedPaths(report)]).toEqual([CLUMPS.path, CREATE.path]);
    expect([...markedItems(report).keys()]).toEqual([CLUMPS.path]);
    expect(unmaintainedPaths(undefined).size).toBe(0);
  });

  it('"abandonado" fica no grupo dos arquivados', () => {
    const [clumps] = report.items;
    expect(clumps && inGroup(clumps, 'archived')).toBe(true);
    expect(clumps && inGroup(clumps, 'stale')).toBe(false);
  });

  it('a data de uma plataforma é a da resposta mais antiga dela', () => {
    expect(checkedAt(report, 'modrinth')).toBe(10);
    expect(checkedAt(report, 'curseforge')).toBe(20);
    expect(checkedAt(makeMaintenanceReport([]), 'modrinth')).toBeNull();
  });

  it('conta anos e meses de calendário completos', () => {
    const now = Date.parse('2026-10-04T12:00:00Z');
    expect(elapsed('2025-02-03T00:00:00Z', now)).toEqual({ years: 1, months: 8 });
    expect(elapsed('2024-10-04T00:00:00Z', now)).toEqual({ years: 2, months: 0 });
    expect(elapsed('2025-02-05T00:00:00Z', now)).toEqual({ years: 1, months: 7 });
  });

  it('o dia que o mês de chegada não tem vira o último dele, como no Rust', () => {
    // 31/08/2024 + 18 meses é 28/02/2026: nesse dia o Rust já conta 18.
    const last = Date.parse('2026-02-28T12:00:00Z');
    expect(elapsed('2024-08-31T00:00:00Z', last)).toEqual({ years: 1, months: 6 });
    const before = Date.parse('2026-02-27T12:00:00Z');
    expect(elapsed('2024-08-31T00:00:00Z', before)).toEqual({ years: 1, months: 5 });
  });
});
