/**
 * Onde a pessoa está, nos termos da interface ("Pack › Mods"), e o pack aberto: o relato
 * (UI-02) leva os dois. Vêm da rota mais funda que está aberta.
 */
import type { TFunction } from 'i18next';

import type { PackId } from '../../lib/ipc/bindings';

type ScreenKey =
  | 'desconhecida'
  | 'primeiraExecucao'
  | 'configuracoes'
  | 'meusPacks'
  | 'criarPack'
  | 'abrirPack'
  | 'importar'
  | 'analisarLog'
  | 'pack'
  | 'mods'
  | 'adicionar'
  | 'configs'
  | 'problemas'
  | 'manutencao'
  | 'sculk'
  | 'historico'
  | 'exportar'
  | 'testar';

/** Tela de cada rota (o `routeId` do TanStack Router). */
const SCREENS: Readonly<Record<string, ScreenKey>> = {
  '/boas-vindas': 'primeiraExecucao',
  '/configuracoes': 'configuracoes',
  '/configuracoes/': 'configuracoes',
  '/configuracoes/$pagina': 'configuracoes',
  '/': 'meusPacks',
  '/packs/': 'meusPacks',
  '/packs/importar': 'importar',
  '/analisar-log': 'analisarLog',
  '/analisar-log/$conversaId': 'analisarLog',
  '/packs/$packId': 'pack',
  '/packs/$packId/': 'pack',
  '/packs/$packId/mods': 'mods',
  '/packs/$packId/adicionar': 'adicionar',
  '/packs/$packId/configs': 'configs',
  '/packs/$packId/problemas': 'problemas',
  '/packs/$packId/problemas/manutencao': 'manutencao',
  '/packs/$packId/ia': 'sculk',
  '/packs/$packId/ia/$conversaId': 'sculk',
  '/packs/$packId/historico': 'historico',
  '/packs/$packId/exportar': 'exportar',
  '/packs/$packId/teste': 'testar',
};

/** Uma rota aberta: o id, os parâmetros e a busca. */
export interface OpenRoute {
  routeId: string;
  params: Record<string, string | undefined>;
  search?: object;
}

/** Criar pack e Abrir pack são diálogos de Meus packs, abertos pela busca (decisão D38). */
function packsDialog(search: object | undefined): ScreenKey | null {
  if (search === undefined) return null;
  if ('criar' in search) return 'criarPack';
  if ('pasta' in search) return 'abrirPack';
  return null;
}

/** A tela e o pack da rota mais funda. */
export function screenOf(
  matches: readonly OpenRoute[],
  t: TFunction<'relato'>,
): { screen: string; packId: PackId | null } {
  const deepest = matches.at(-1);
  let key = (deepest && SCREENS[deepest.routeId]) ?? 'desconhecida';
  if (key === 'meusPacks') key = packsDialog(deepest?.search) ?? key;
  const packId = deepest?.params.packId ?? null;
  return { screen: t(`telas.${key}`), packId };
}
