/**
 * Os tipos da página Adicionar, na ordem do seletor. À parte do `AddPanel` porque a rota os lê na
 * abertura do app: importados de lá, trariam a página inteira junto.
 */
import type { ProjectKind } from '../../lib/ipc/bindings';

export const PROJECT_KINDS: readonly ProjectKind[] = ['mod', 'resourcePack', 'shader', 'modpack'];
