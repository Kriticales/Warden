/**
 * Dados da seção Configs com as três origens juntas (SPEC T12; ADR-0067): a lista juntada
 * (`config_overview`), só as pessoais que ainda estão no pack (`config_personal_in_pack`), as
 * diferenças de um arquivo entre o teste e o pack (`config_compare`), "Trazer para o pack"
 * (`config_bring`; vários de uma vez, `config_bring_many`), "Tirar do pack" (`config_take_out`),
 * "Voltar ao do pack" (`config_revert`) e as configs pessoais
 * (`config_mark_personal`, `config_unmark_personal`, `config_keep_personal_out`).
 *
 * Regra do disco como verdade, como o resto da seção: a lista e a comparação são relidas ao
 * abrir a seção e quando a janela escondida reaparece; a comparação aberta, também a cada volta
 * com Alt+Tab (a lista abre todas as configs dos dois lados e fica de fora); as ações invalidam tudo de configs do pack (a lista,
 * os arquivos abertos, a busca) e a linha do pack (alterações não salvas).
 */
import { useQuery } from '@tanstack/react-query';

import { READ_ON_WINDOW_FOCUS } from '../../../app/window-focus';
import { commands, type PackId } from '../../../lib/ipc/bindings';
import { queryKeys } from '../../../lib/ipc/keys';
import { commandQuery, useCommandMutation } from '../../../lib/ipc/query';
import { unwrap } from '../../../lib/ipc/result';
import { editorKeys } from '../../pack-editor/api';
import { packsKeys } from '../../packs/api';
import { configsKeys } from '../api';

export const placesKeys = {
  overview: (packId: PackId) => [...configsKeys.all(packId), 'overview'] as const,
  personalInPack: (packId: PackId) => [...configsKeys.all(packId), 'personalInPack'] as const,
  compare: (packId: PackId, path: string) => [...configsKeys.all(packId), 'compare', path] as const,
};

const fromDisk = {
  staleTime: 0,
  refetchOnMount: 'always',
  refetchOnWindowFocus: 'always',
} as const;

export function useConfigOverview(packId: PackId, enabled = true) {
  return useQuery({
    ...commandQuery(placesKeys.overview(packId), () => commands.configOverview(packId)),
    ...fromDisk,
    enabled,
  });
}

/** As configs pessoais que ainda estão no pack: o que decide a faixa, sem reler a lista inteira. */
export function usePersonalInPack(packId: PackId, enabled = true) {
  return useQuery({
    ...commandQuery(placesKeys.personalInPack(packId), () => commands.configPersonalInPack(packId)),
    ...fromDisk,
    enabled,
  });
}

export function useConfigCompare(packId: PackId, path: string | null, enabled = true) {
  return useQuery({
    ...commandQuery(placesKeys.compare(packId, path ?? ''), () =>
      commands.configCompare(packId, path ?? ''),
    ),
    ...fromDisk,
    meta: READ_ON_WINDOW_FOCUS,
    enabled: enabled && path !== null,
  });
}

/** Tudo de configs do pack, a linha e a lista de Meus packs (alterações não salvas). */
function configsWide(packId: PackId) {
  return [configsKeys.all(packId), packsKeys.row(packId), packsKeys.list];
}

export interface CopyRequest {
  path: string;
  /** Só estas chaves; sem elas, o arquivo inteiro. */
  keys?: string[] | null;
}

/** "Trazer para o pack": grava no pack o arquivo do teste (ou só as chaves). */
export function useBring(packId: PackId) {
  return useCommandMutation(
    ({ path, keys }: CopyRequest) => commands.configBring(packId, path, keys ?? null),
    { invalidates: configsWide(packId) },
  );
}

/** "Trazer para o pack" para vários arquivos inteiros, numa transação só. */
export function useBringMany(packId: PackId) {
  return useCommandMutation((paths: string[]) => commands.configBringMany(packId, paths), {
    invalidates: configsWide(packId),
  });
}

export interface TakeOutRequest {
  paths: string[];
  /** A pessoa confirmou que, sem teste local, os arquivos são apagados. */
  deleteWithoutTest: boolean;
}

/** "Tirar do pack": os arquivos saem do pack e continuam no teste local (ADR-0172). */
export function useTakeOut(packId: PackId) {
  return useCommandMutation(
    ({ paths, deleteWithoutTest }: TakeOutRequest) =>
      commands.configTakeOut(packId, paths, deleteWithoutTest),
    { invalidates: configsWide(packId) },
  );
}

/** Quais das configs do pack voltam pelo Histórico como estão agora. */
export async function keptInVersions(packId: PackId, paths: string[]): Promise<string[]> {
  return unwrap(await commands.configKeptInVersions(packId, paths));
}

/** "Voltar ao do pack": grava no teste o arquivo do pack (ou só as chaves). */
export function useRevert(packId: PackId) {
  return useCommandMutation(
    ({ path, keys }: CopyRequest) => commands.configRevert(packId, path, keys ?? null),
    { invalidates: configsWide(packId) },
  );
}

/** "Marcar como pessoal" (se estava no pack, sai dele). */
export function useMarkPersonal(packId: PackId) {
  return useCommandMutation((path: string) => commands.configMarkPersonal(packId, path), {
    invalidates: [queryKeys.pack(packId), packsKeys.row(packId), packsKeys.list],
  });
}

/**
 * "Deixar de ser pessoal". A cópia guardada pode criar a pasta do teste local, e o menu do Testar
 * mostra se ela existe (`instanceExists`, nos ajustes do teste).
 */
export function useUnmarkPersonal(packId: PackId) {
  return useCommandMutation((path: string) => commands.configUnmarkPersonal(packId, path), {
    invalidates: [...configsWide(packId), editorKeys.testSettings(packId)],
  });
}

/** A migração do ADR-0067: tira do pack as configs pessoais, com a cópia guardada aqui. */
export function useKeepPersonalOut(packId: PackId) {
  return useCommandMutation((paths: string[]) => commands.configKeepPersonalOut(packId, paths), {
    invalidates: [queryKeys.pack(packId), packsKeys.row(packId), packsKeys.list],
  });
}
