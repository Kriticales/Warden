/**
 * Partes do resultado do teste, abaixo do título (SPEC T13 passo 7). **Registro
 * acréscimo-apenas** (ROADMAP §1): a C-03 acrescenta "O que mudou durante o teste" (ordem 100);
 * a D-03 troca a linha `why-crashed` pela análise do travamento ("Por que travou" com a causa e
 * a correção); a L-10, o resumo do desempenho ("Abriu em …", ordem 50); a L-12, "Desempenho";
 * a W-10, "Esta versão está mais pesada" (ordem 10, logo abaixo do título); a D-12, "Encontrar o mod culpado" (ordem 205); a D-04,
 * "✦ Perguntar ao Sculk" (ordem 210). Cada
 * componente devolve `null` quando não tem nada a mostrar.
 */
import type { ComponentType } from 'react';

import type { ConsoleLine, PackId, TestSessionSummary } from '../../lib/ipc/bindings';
import { BisectOffer } from '../bisect/CrashEntry';
import { CaptureBlock } from '../capture/CaptureBlock';
import { AskAiBlock } from '../diagnostics/ai/AskAi';
import { WhyCrashed } from '../diagnostics/crash/WhyCrashed';
import { PlayerResult } from './clean/PlayerResult';
import { HeavierResult } from './perf-compare/HeavierResult';
import { PerfSummary } from './perf-strip/PerfStrip';
import { PerfReport } from './perf-report/PerfReport';
import { ServerResult } from './server/ServerResult';

export interface ResultBlockProps {
  packId: PackId;
  session: TestSessionSummary;
  /** O console da sessão (ao vivo ou lido do log gravado). */
  lines: readonly ConsoleLine[];
}

export interface ResultBlock {
  id: string;
  order: number;
  component: ComponentType<ResultBlockProps>;
}

/** Registro acréscimo-apenas: uma linha por parte. */
export const resultBlocks: readonly ResultBlock[] = [
  { id: 'perf-summary', order: 50, component: PerfSummary },
  { id: 'capture', order: 100, component: CaptureBlock },
  { id: 'why-crashed', order: 200, component: WhyCrashed },
  // L-07: o que o jogador recebeu × o pack.
  { id: 'player', order: 75, component: PlayerResult },
  // L-09: o que aconteceu em cada lado no "Testar como servidor".
  { id: 'server-result', order: 20, component: ServerResult },
  // D-04: "✦ Perguntar ao Sculk" logo depois do "Por que travou".
  { id: 'ai-help', order: 210, component: AskAiBlock },
  // L-12: "Desempenho" (tempo por mod e spark), logo depois do "Abriu em …" (protótipo).
  { id: 'perf-profile', order: 60, component: PerfReport },
  // D-12: "Encontrar o mod culpado", logo depois de "Por que travou".
  { id: 'bisect-offer', order: 205, component: BisectOffer },
  // W-10: "Esta versão está mais pesada".
  { id: 'heavier', order: 10, component: HeavierResult },
];

export function orderedBlocks(blocks: readonly ResultBlock[] = resultBlocks): ResultBlock[] {
  return [...blocks].sort((a, b) => a.order - b.order);
}
