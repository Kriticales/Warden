/**
 * Lógica da manutenção dos mods, sem React (SPEC T29): a situação de cada item, o que entra
 * na lista de Mods e os grupos da página. A situação vem do Rust; aqui só se organiza.
 */
import type { MaintenanceItem, MaintenanceReport, SourceProblem } from '../../lib/ipc/bindings';

export type Situation =
  'fileRemoved' | 'projectRemoved' | 'archived' | 'abandoned' | 'stale' | 'noLatestMinecraft';

export type Platform = 'modrinth' | 'curseforge';

export const PLATFORMS: readonly Platform[] = ['modrinth', 'curseforge'];

export function platformOf(item: MaintenanceItem): Platform {
  return item.source === 'curseforge' ? 'curseforge' : 'modrinth';
}

export function situationOf(item: MaintenanceItem): Situation | null {
  const finding = item.finding?.finding;
  switch (finding?.rule) {
    case 'E_MAINT_FILE_REMOVED':
      return 'fileRemoved';
    case 'W_MAINT_PROJECT_REMOVED':
      return 'projectRemoved';
    case 'W_MAINT_ARCHIVED':
      return finding.titleKey === 'W_MAINT_ABANDONED' ? 'abandoned' : 'archived';
    case 'I_MAINT_STALE':
      return 'stale';
    case 'I_MAINT_NO_LATEST_MC':
      return 'noLatestMinecraft';
    case undefined:
    default:
      return null;
  }
}

export function isIgnored(item: MaintenanceItem): boolean {
  return item.finding?.ignored ?? false;
}

/** O campo que justifica a situação ("status=8", "fileStatus=7", "updated=<data>"...). */
export function evidenceField(item: MaintenanceItem): string {
  return item.finding?.finding.params.field ?? '';
}

/** Os caminhos do filtro "Sem manutenção": toda situação que a pessoa não mandou ignorar. */
export function unmaintainedPaths(report: MaintenanceReport | undefined): ReadonlySet<string> {
  return new Set(
    (report?.items ?? [])
      .filter((item) => situationOf(item) !== null && !isIgnored(item))
      .map((item) => item.path),
  );
}

/**
 * O item que ganha marca na linha da lista de Mods: o que pede atenção. "Sem versão para o
 * Minecraft mais novo" fica só na página e no filtro (SPEC T29).
 */
export function markedItems(
  report: MaintenanceReport | undefined,
): ReadonlyMap<string, MaintenanceItem> {
  return new Map(
    (report?.items ?? [])
      .filter((item) => {
        const situation = situationOf(item);
        return situation !== null && situation !== 'noLatestMinecraft' && !isIgnored(item);
      })
      .map((item) => [item.path, item]),
  );
}

/** Grupos da página, do mais grave para o menos (SPEC T29). "Abandonado" vai com "Arquivado". */
export const GROUPS = ['fileRemoved', 'projectRemoved', 'archived', 'stale'] as const;

export type Group = (typeof GROUPS)[number];

export function inGroup(item: MaintenanceItem, group: Group): boolean {
  const situation = situationOf(item);
  return situation === group || (group === 'archived' && situation === 'abandoned');
}

/** Itens que nenhuma plataforma respondeu, nem agora nem antes. */
export function uncheckedItems(report: MaintenanceReport): MaintenanceItem[] {
  return report.items.filter((item) => item.checkedAtMs === null);
}

/** De quando é a resposta mais antiga de uma plataforma (`null`: nenhuma). */
export function checkedAt(report: MaintenanceReport, platform: Platform): number | null {
  const times = report.items
    .filter((item) => platformOf(item) === platform)
    .flatMap((item) => (item.checkedAtMs === null ? [] : [item.checkedAtMs]));
  return times.length === 0 ? null : Math.min(...times);
}

export function hasPlatform(report: MaintenanceReport, platform: Platform): boolean {
  return report.items.some((item) => platformOf(item) === platform);
}

export function problemOf(report: MaintenanceReport, platform: Platform): SourceProblem | null {
  return platform === 'modrinth' ? report.modrinth : report.curseforge;
}

/** Anos e meses inteiros de calendário entre a data (RFC 3339) e `now`. */
export function elapsed(date: string, now: number): { years: number; months: number } {
  const from = new Date(date);
  const to = new Date(now);
  let months =
    (to.getUTCFullYear() - from.getUTCFullYear()) * 12 + to.getUTCMonth() - from.getUTCMonth();
  // Como no Rust: o dia que o mês de chegada não tem vira o último dele.
  const lastDay = new Date(Date.UTC(to.getUTCFullYear(), to.getUTCMonth() + 1, 0)).getUTCDate();
  if (to.getUTCDate() < Math.min(from.getUTCDate(), lastDay)) months -= 1;
  const whole = Math.max(0, months);
  return { years: Math.floor(whole / 12), months: whole % 12 };
}
