/**
 * Frases da página "Itens repetidos entre mods" montadas com os dados da análise: o resumo de
 * cada material, a sugestão e quando os arquivos foram lidos.
 */
import type { TFunction } from 'i18next';

import { dayRelation, formatDate, formatTime } from '../../../lib/format';
import type { MaterialKind, MaterialMod, RepeatedMaterial } from '../../../lib/ipc/bindings';

type T = TFunction<'itensRepetidos'>;

const FEMININE: ReadonlySet<MaterialKind> = new Set<MaterialKind>(['plate', 'nugget']);

/** Até aqui, os mods que geram o minério são citados pelo nome. */
const NAMED_MODS = 3;

/** "hoje às 14:20", "ontem às 21:40" ou "03/09/2026". */
export function whenText(t: T, ms: number, now: number = Date.now()): string {
  return t(`quando.${dayRelation(ms, now)}`, { hora: formatTime(ms), data: formatDate(ms) });
}

/** Se nenhum mod declara a ligação do minério com o bioma (como no Fabric). */
function onlyProbableOre(material: RepeatedMaterial): boolean {
  return !material.mods.some((mod) => mod.ore === 'certain');
}

/** "3 mods têm o próprio lingote · 2 geram minério". */
export function summaryText(t: T, material: RepeatedMaterial, approximate: boolean): string {
  const probable = onlyProbableOre(material);
  const count = material.oreMods;
  if (material.itemMods < 2) {
    return t(probable ? 'resumo.soMinerioProvavel' : 'resumo.soMinerio', { count });
  }
  const parts: string[] = [
    t('resumo.itens', {
      count: material.itemMods,
      proprio: t(`tipos.${material.kind}.proprio`),
    }),
  ];
  // Nas versões antigas, não achar a geração não quer dizer que ela não existe.
  if (count > 0) {
    parts.push(t(probable ? 'resumo.minerioProvavel' : 'resumo.minerio', { count }));
  } else if (!approximate) {
    parts.push(t('resumo.minerio', { count }));
  }
  if (approximate) parts.push(t('resumo.provavel'));
  return parts.join(' · ');
}

/** "o outro", "os outros", "a outra" ou "as outras": os que o unificador esconde. */
function others(t: T, material: RepeatedMaterial): { count: number; outro: string } {
  const count = Math.max(1, material.itemMods - 1);
  const outro = FEMININE.has(material.kind)
    ? t('outro.feminino', { count })
    : t('outro.masculino', { count });
  return { count, outro };
}

/** A frase da sugestão, depois de "Sugestão:". `oreStays`: o mod não mexe no minério. */
export function suggestionText(
  t: T,
  material: RepeatedMaterial,
  { name, approximate, oreStays }: { name: string; approximate: boolean; oreStays: boolean },
): string {
  if (approximate) return t('conserto.antiga', { nome: name });
  const um = t(`tipos.${material.kind}.um`);
  return material.oreRepeated && oreStays
    ? t('conserto.minerio', { nome: name, um, minerios: material.oreMods })
    : t('conserto.item', { nome: name, um, outro: others(t, material).outro });
}

/** O que o unificador do pack já faz por este material. */
export function solvedText(t: T, material: RepeatedMaterial, hidesInJei: boolean): string {
  const um = t(`tipos.${material.kind}.um`);
  if (material.oreRepeated) {
    return t('conserto.feitoMinerio', { um, minerios: material.oreMods });
  }
  if (!hidesInJei) return t('conserto.feito', { um });
  const { count, outro } = others(t, material);
  return FEMININE.has(material.kind)
    ? t('conserto.feitoItemF', { count, um, outro })
    : t('conserto.feitoItem', { count, um, outro });
}

/** "do Mekanism e do Thermal Foundation"; `null` quando são muitos para citar. */
export function oreOwnersText(t: T, mods: readonly MaterialMod[]): string | null {
  if (mods.length > NAMED_MODS) return null;
  return new Intl.ListFormat('pt-BR').format(
    mods.map((mod) => t('evidencia.doMod', { nome: mod.name })),
  );
}
