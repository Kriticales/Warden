/**
 * Regras puras de notas e grupos (SPEC T31), sem React: o que cada item tem, a contagem de cada
 * grupo e as validações que a tela repete do Rust.
 */
import type { Annotations, ModAnnotation, ModGroup } from '../../../lib/ipc/bindings';

export const MAX_NOTE = 200;
export const MAX_GROUP_NAME = 32;

/** Pack sem notas, ou antes de o inventário chegar. */
export const NO_ANNOTATIONS: Annotations = {
  groups: [],
  items: {},
  error: null,
  errorLine: null,
};

/** A entrada do item (`undefined` se não há nota nem grupo). */
export function entryOf(
  annotations: Annotations,
  path: string,
): Partial<ModAnnotation> | undefined {
  return Object.hasOwn(annotations.items, path) ? annotations.items[path] : undefined;
}

/** Os grupos de cada item, na ordem em que os grupos foram criados. */
export function groupsByPath(annotations: Annotations): ReadonlyMap<string, readonly ModGroup[]> {
  const result = new Map<string, readonly ModGroup[]>();
  for (const [path, entry] of Object.entries(annotations.items)) {
    const ids = new Set(entry.groups ?? []);
    const groups = annotations.groups.filter((group) => ids.has(group.id));
    if (groups.length > 0) result.set(path, groups);
  }
  return result;
}

/** Quantos itens há em cada grupo (zero para os vazios). */
export function membersByGroup(annotations: Annotations): ReadonlyMap<string, number> {
  const counts = new Map(annotations.groups.map((group) => [group.id, 0]));
  for (const entry of Object.values(annotations.items)) {
    for (const id of entry.groups ?? []) {
      const count = counts.get(id);
      if (count !== undefined) counts.set(id, count + 1);
    }
  }
  return counts;
}

/**
 * A nota como pode ser digitada: numa linha só (o Rust recusa caracteres de controle) e com até
 * {@link MAX_NOTE} caracteres.
 */
export function cleanNote(text: string): string {
  return Array.from(text.replace(/\p{Cc}+/gu, ' '))
    .slice(0, MAX_NOTE)
    .join('');
}

/** O nome, sem espaços nas pontas, se vale para um grupo novo; senão `null`. */
export function newGroupName(name: string, groups: readonly ModGroup[]): string | null {
  const trimmed = name.trim();
  const lower = trimmed.toLowerCase();
  const valid =
    trimmed !== '' &&
    Array.from(trimmed).length <= MAX_GROUP_NAME &&
    !groups.some((group) => group.name.trim().toLowerCase() === lower);
  return valid ? trimmed : null;
}
