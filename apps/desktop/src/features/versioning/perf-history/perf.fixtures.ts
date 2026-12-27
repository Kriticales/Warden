/**
 * Respostas do `perf_history` e perfis para os testes de componente de Desempenho entre
 * versões (SPEC T33): reflexo dos tipos gerados em `bindings.ts`.
 */
import type {
  HistoryComparison,
  HistoryExclusions,
  HistoryMeasure,
  HistoryPoint,
  PerfHistory,
  TestProfilesView,
} from '../../../lib/ipc/bindings';
import { makeProfile, makeProfilesView } from '../../test/profiles/profiles.fixtures';

export function makeMeasure(
  median: number | null,
  tests: number,
  previous: number | null = null,
): HistoryMeasure {
  return { median, tests, previous };
}

export function makePoint(
  version: string | null,
  loadMs: number | null,
  tests: number,
  previousMs: number | null = null,
  overrides: Partial<HistoryPoint> = {},
): HistoryPoint {
  return {
    version,
    date: version === null ? null : '2026-09-28T12:00:00-03:00',
    loadTime: makeMeasure(loadMs, tests, previousMs),
    memory: makeMeasure(loadMs === null ? null : 5_120, tests, previousMs === null ? null : 4_900),
    tick: makeMeasure(null, 0),
    comparison: null,
    selected: false,
    ...overrides,
  };
}

export function makeComparison(overrides: Partial<HistoryComparison> = {}): HistoryComparison {
  return {
    version: '1.4.2',
    tests: 3,
    few: false,
    heavier: 'loadTime',
    percent: 21,
    ...overrides,
  };
}

export function makeExclusions(overrides: Partial<HistoryExclusions> = {}): HistoryExclusions {
  return {
    performance: 0,
    otherMode: 0,
    crashed: 0,
    notLoaded: 0,
    firstLaunch: 0,
    machine: 0,
    profiles: [],
    unsaved: 0,
    ...overrides,
  };
}

/** Quatro versões (a 1.4.1 sem testes), sem nenhuma mais pesada. */
export function makePerfHistory(overrides: Partial<PerfHistory> = {}): PerfHistory {
  return {
    profile: 'default',
    profileName: '',
    profileTested: true,
    versions: [
      makePoint('1.3.0', 91_000, 3),
      makePoint('1.4.0', 98_000, 4, 91_000),
      makePoint('1.4.1', null, 0, 98_000),
      makePoint('1.4.2', 104_000, 3, 98_000),
    ],
    now: null,
    excluded: makeExclusions(),
    ...overrides,
  };
}

/** A 1.5.0 abre 21% mais devagar que a 1.4.2 (o exemplo da SPEC). */
export function makeHeavierHistory(overrides: Partial<PerfHistory> = {}): PerfHistory {
  const base = makePerfHistory();
  return {
    ...base,
    versions: [
      ...base.versions,
      makePoint('1.5.0', 126_000, 3, 104_000, { comparison: makeComparison(), selected: true }),
    ],
    ...overrides,
  };
}

/** Padrão (ativo) e PC fraco. */
export function makeTwoProfiles(): TestProfilesView {
  return makeProfilesView({
    profiles: [
      makeProfile('default', '', { memory: { mode: 'fixed', mb: 6144 } }),
      makeProfile('fraco', 'PC fraco', { memory: { mode: 'fixed', mb: 4096 } }),
    ],
  });
}
