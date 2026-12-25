/**
 * Larguras da coluna de conteúdo (HANDOFF §5; tokens `--size-content-*`). A coluna fica
 * centralizada na área principal; o cabeçalho de página e as ações acompanham a mesma coluna.
 *
 * - `read`: leitura e formulários (Configurações), até 880 px.
 * - `default`: o padrão, até 1180 px.
 * - `wide`: listas e grades que aproveitam telas largas (Mods), até 1600 px.
 * - `full`: a janela toda. Dentro do pack, sem a margem da área principal (Configs, Adicionar); em
 *   `AppPage`, com a margem normal (Meus packs, ADR-0170).
 */
import { cn } from '../../lib/cn';

export type ContentWidth = 'read' | 'default' | 'wide' | 'full';

export function contentClass(width: ContentWidth): string {
  return cn('content', width !== 'default' && `content--${width}`);
}

/** A classe da área principal (`<main>`) para a largura do conteúdo: `full` tira a margem dela. */
export function mainClass(width: ContentWidth): string {
  return cn('app__main', width === 'full' && 'app__main--full');
}
