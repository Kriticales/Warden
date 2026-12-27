/** Dados dos testes da manutenção dos mods: o relatório como o Rust o monta. */
import type {
  InventoryItem,
  MaintenanceItem,
  MaintenanceReport,
  RuleCode,
  Severity,
} from '../../lib/ipc/bindings';
import { makeItem } from '../pack-editor/editor.fixtures';

/** Hoje, às 14:02, no fuso do teste. */
export const CHECKED_AT = new Date().setHours(14, 2, 0, 0);

/** Um ano e oito meses antes da verificação (dia 1º: a conta de meses não depende do dia). */
export const STALE_DATE = new Date(
  Date.UTC(new Date().getUTCFullYear(), new Date().getUTCMonth() - 20, 1, 12),
).toISOString();

export const XAERO = makeItem({
  name: "Xaero's Minimap",
  version: '24.6.1',
  fileName: 'Xaeros_Minimap_24.6.1.jar',
  source: 'curseforge',
  sourceVersionId: '100',
});
export const CLUMPS = makeItem({ name: 'Clumps', version: '12.0.0.4', source: 'curseforge' });
export const GONE = makeItem({ name: 'Old Gadgets', version: '1.0.0', source: 'modrinth' });
export const BORDERS = makeItem({ name: 'Item Borders', version: '1.2.2', source: 'modrinth' });
export const CREATE = makeItem({ name: 'Create', version: '0.5.1', source: 'modrinth' });

interface Situation {
  rule: RuleCode;
  severity: Severity;
  titleKey?: string;
  params: Record<string, string>;
}

export const REMOVED_FILE: Situation = {
  rule: 'E_MAINT_FILE_REMOVED',
  severity: 'error',
  params: { field: 'id' },
};
export const ABANDONED: Situation = {
  rule: 'W_MAINT_ARCHIVED',
  severity: 'warning',
  titleKey: 'W_MAINT_ABANDONED',
  params: { field: 'status=8' },
};
export const PROJECT_REMOVED: Situation = {
  rule: 'W_MAINT_PROJECT_REMOVED',
  severity: 'warning',
  params: { field: 'id' },
};
export const STALE: Situation = {
  rule: 'I_MAINT_STALE',
  severity: 'info',
  params: { field: 'updated=2025-01-14T12:00:00Z' },
};
export const NO_LATEST: Situation = {
  rule: 'I_MAINT_NO_LATEST_MC',
  severity: 'info',
  params: { field: 'game_versions=1.21.1', supported: '1.21.1' },
};

/** Uma linha do relatório. Sem `situation`, o mod está em dia. */
export function makeMaintenanceItem(
  mod: InventoryItem,
  situation: Situation | null = null,
  overrides: Partial<MaintenanceItem> & { ignored?: boolean } = {},
): MaintenanceItem {
  const { ignored = false, ...rest } = overrides;
  return {
    path: mod.path,
    source: mod.source,
    checkedAtMs: CHECKED_AT,
    latestFile: '2025-01-14T12:00:00Z',
    finding: situation
      ? {
          id: `${situation.rule}|${mod.path}`,
          finding: {
            rule: situation.rule,
            severity: situation.severity,
            titleKey: situation.titleKey ?? situation.rule,
            params: situation.params,
            items: [{ kind: 'metafile', path: mod.path }],
            evidence: [],
            fixes: [],
          },
          items: [],
          pattern: null,
          labels: {},
          ignored,
        }
      : null,
    ...rest,
  };
}

export function makeMaintenanceReport(
  items: MaintenanceItem[],
  overrides: Partial<MaintenanceReport> = {},
): MaintenanceReport {
  return {
    items,
    local: 0,
    latestRelease: '1.21.9',
    modrinth: null,
    curseforge: null,
    ...overrides,
  };
}
