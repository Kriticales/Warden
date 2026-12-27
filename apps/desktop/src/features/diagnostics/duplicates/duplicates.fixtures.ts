/** Dados de teste da página "Itens repetidos entre mods": os do protótipo aprovado. */
import type {
  DuplicatesReport,
  DuplicatesView,
  MaterialMod,
  RepeatedMaterial,
  UnifierRef,
} from '../../../lib/ipc/bindings';
import { BASE_TIME_MS } from '../../../test/factories';

export const ALMOST_UNIFIED: UnifierRef = {
  id: 'almostunified',
  name: 'AlmostUnified',
  modrinthId: 'sdaSaQEz',
  curseforgeId: 633823,
  outdatedSince: null,
};

export const UNIDICT: UnifierRef = {
  id: 'unidict',
  name: 'UniDict',
  modrinthId: 'deXLECwV',
  curseforgeId: 244258,
  outdatedSince: 2021,
};

export function makeMaterialMod(overrides: Partial<MaterialMod> = {}): MaterialMod {
  return {
    namespace: 'mekanism',
    name: 'Mekanism',
    item: 'mods/mekanism.pw.toml',
    itemId: 'mekanism:ingot_lead',
    file: 'data/forge/tags/items/ingots/lead.json',
    ore: null,
    oreFile: null,
    ...overrides,
  };
}

const THERMAL = {
  namespace: 'thermal',
  name: 'Thermal Foundation',
  item: 'mods/thermal-foundation.pw.toml',
};
const LEAD_ORE = 'data/mekanism/worldgen/configured_feature/ore_lead_normal.json';

/** Chumbo: 3 mods com lingote, 2 com minério. */
export function makeMaterial(overrides: Partial<RepeatedMaterial> = {}): RepeatedMaterial {
  return {
    id: 'lead',
    name: 'Chumbo',
    kind: 'ingot',
    itemMods: 3,
    oreMods: 2,
    mods: [
      makeMaterialMod({ ore: 'certain', oreFile: LEAD_ORE }),
      makeMaterialMod({
        ...THERMAL,
        itemId: 'thermal:lead_ingot',
        ore: 'certain',
        oreFile: 'data/thermal/worldgen/configured_feature/lead_ore.json',
      }),
      makeMaterialMod({
        namespace: 'immersiveengineering',
        name: 'Immersive Engineering',
        item: 'mods/immersive-engineering.pw.toml',
        itemId: 'immersiveengineering:ingot_lead',
      }),
    ],
    evidence: { type: 'tag', tags: ['forge:ingots/lead'], mods: 3 },
    oreFolder: 'worldgen/configured_feature',
    confidence: 'certain',
    unified: false,
    oreRepeated: true,
    ...overrides,
  };
}

/** Estanho: 2 mods com lingote, só 1 com minério. */
export function makeTin(overrides: Partial<RepeatedMaterial> = {}): RepeatedMaterial {
  return makeMaterial({
    id: 'tin',
    name: 'Estanho',
    itemMods: 2,
    oreMods: 1,
    mods: [
      makeMaterialMod({ itemId: 'mekanism:ingot_tin', ore: 'certain', oreFile: LEAD_ORE }),
      makeMaterialMod({ ...THERMAL, itemId: 'thermal:tin_ingot' }),
    ],
    evidence: { type: 'tag', tags: ['forge:ingots/tin'], mods: 2 },
    oreRepeated: false,
    ...overrides,
  });
}

export function makeDuplicates(
  report: Partial<DuplicatesReport> = {},
  view: Partial<Omit<DuplicatesView, 'report'>> = {},
): DuplicatesView {
  return {
    checkedAtMs: BASE_TIME_MS,
    origin: 'test',
    loader: 'forge',
    unread: 0,
    report: {
      minecraft: '1.20.1',
      approximate: false,
      mods: 124,
      materials: [makeMaterial(), makeTin()],
      solution: { type: 'suggested', unifier: ALMOST_UNIFIED, ore: 'unsupported' },
      generators: [],
      ...report,
    },
    ...view,
  };
}

/** O pack 1.12.2 do protótipo, com a leitura aproximada. */
export function makeLegacyDuplicates(): DuplicatesView {
  const copper = makeMaterial({
    id: 'copper',
    name: 'Cobre',
    itemMods: 2,
    oreMods: 0,
    mods: [
      makeMaterialMod({ itemId: 'item.copperIngot', file: 'assets/mekanism/lang/en_us.lang' }),
      makeMaterialMod({ ...THERMAL, itemId: 'item.thermalfoundation.material.ingotCopper' }),
    ],
    evidence: { type: 'name', name: 'ingotCopper', mods: 2 },
    oreFolder: null,
    confidence: 'probable',
    oreRepeated: false,
  });
  return makeDuplicates({
    minecraft: '1.12.2',
    approximate: true,
    materials: [copper],
    solution: { type: 'suggested', unifier: UNIDICT, ore: 'unsupported' },
  });
}
