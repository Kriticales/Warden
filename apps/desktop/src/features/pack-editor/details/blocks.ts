/**
 * Blocos do painel de detalhes do item (SPEC T07). **Registro acréscimo-apenas** (ROADMAP §1,
 * D4): cada tarefa acrescenta uma linha com o seu bloco, na posição dada por `order`.
 *
 * Os blocos da P1-08, de cima para baixo: cabeçalho (100), aviso de origem (150), descrição
 * (200), versão instalada e arquivo (300), lado (400) e novidades da versão (800). A P1-14
 * acrescentou "Mais opções" (900: fixar versão e opcional). Reservados: 500 para "Depende de /
 * Usado por / Por que está no pack" (D-07) e 600 para "O que este mod altera no jogo" (raio-x,
 * D-10). Da 1.2: "Nota e grupos" (110, no topo); segurança e manutenção usam o mesmo registro.
 *
 * Um bloco devolve `null` quando não tem o que mostrar para aquele item.
 */
import type { ComponentType } from 'react';

import type { InventoryItem, ItemDetails, PackId } from '../../../lib/ipc/bindings';
import { UpdateBlock } from '../../updates/UpdateBlock';
import { NoteBlock } from '../annotations/NoteBlock';
import { ChangeVersionBlock } from '../change-version/ChangeVersionBlock';
import { GraphLinkBlock } from '../graph/GraphLinkBlock';
import { ItemOptionsBlock } from '../item-options/ItemOptionsBlock';
import { ChangelogBlock } from './blocks/ChangelogBlock';
import { DependenciesBlock } from './dependencies/DependenciesBlock';
import { DescriptionBlock } from './blocks/DescriptionBlock';
import { HeadBlock } from './blocks/HeadBlock';
import { OriginBlock } from './blocks/OriginBlock';
import { SideBlock } from './blocks/SideBlock';
import { VersionBlock } from './blocks/VersionBlock';
import { XrayBlock } from '../xray/XrayBlock';

/** O que todo bloco recebe. */
export interface DetailBlockProps {
  packId: PackId;
  /** O item, da lista (sempre presente, mesmo sem internet). */
  item: InventoryItem;
  /** Os detalhes da fonte (`undefined` enquanto carregam ou se falharem). */
  details: ItemDetails | undefined;
}

export interface DetailBlock {
  /** Identificador estável. */
  id: string;
  /** Posição no painel (crescente). */
  order: number;
  component: ComponentType<DetailBlockProps>;
}

/** Registro acréscimo-apenas: uma linha por bloco. */
export const detailBlocks: readonly DetailBlock[] = [
  { id: 'cabecalho', order: 100, component: HeadBlock },
  { id: 'nota-e-grupos', order: 110, component: NoteBlock },
  { id: 'origem', order: 150, component: OriginBlock },
  { id: 'atualizacao', order: 160, component: UpdateBlock },
  { id: 'descricao', order: 200, component: DescriptionBlock },
  { id: 'versao', order: 300, component: VersionBlock },
  { id: 'lado', order: 400, component: SideBlock },
  { id: 'dependencias', order: 500, component: DependenciesBlock },
  { id: 'ver-no-grafo', order: 510, component: GraphLinkBlock },
  { id: 'raio-x', order: 600, component: XrayBlock },
  { id: 'novidades', order: 800, component: ChangelogBlock },
  { id: 'trocar-versao', order: 850, component: ChangeVersionBlock },
  { id: 'mais-opcoes', order: 900, component: ItemOptionsBlock },
];

/** Os blocos na ordem do painel. */
export function orderedBlocks(blocks: readonly DetailBlock[] = detailBlocks): DetailBlock[] {
  return [...blocks].sort((a, b) => a.order - b.order);
}
