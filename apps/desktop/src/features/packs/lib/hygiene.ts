import type { HygieneFinding } from '../../../lib/ipc/bindings';

const PERSONAL_FOLDERS: ReadonlySet<string> = new Set(['saves', 'screenshots']);

/**
 * Mundos e capturas de tela são arquivos da pessoa: na limpeza vêm desmarcados (SPEC T04,
 * ADR-0081). O que só o índice lista vem marcado: não há arquivo a perder.
 */
export function startsUnchecked(item: HygieneFinding): boolean {
  return item.onDisk && PERSONAL_FOLDERS.has(item.path.toLowerCase());
}
