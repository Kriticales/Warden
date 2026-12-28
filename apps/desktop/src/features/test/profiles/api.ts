/**
 * Perfis do teste (SPEC T11; ROADMAP L-08): consulta e mudanças sobre `test_profile*`.
 *
 * A chave fica dentro da dos Ajustes do teste (`editorKeys.testSettings`): toda mudança de
 * perfil invalida o prefixo inteiro, e assim tudo o que mostra os ajustes do teste fica atual
 * de uma vez (o botão Testar com o perfil ativo, o menu ▾, o diálogo, o "Este teste" da tela
 * do teste e a memória da instância do Prism). O que muda os ajustes por outro caminho
 * (Recriar instância) também invalida o prefixo. O relatório de Problemas e a nota de saúde são
 * relidos junto: a verificação do pack confere os opcionais e o Java do perfil ativo. O
 * desempenho entre versões também: o perfil em uso decide quais testes ele compara.
 */
import { useQuery } from '@tanstack/react-query';

import {
  commands,
  type PackId,
  type ProfileFields,
  type TestProfile,
} from '../../../lib/ipc/bindings';
import {
  commandQuery,
  useCommandMutation,
  type CommandMutationOptions,
} from '../../../lib/ipc/query';
import { diagnosticsKeys } from '../../diagnostics/api';
import { healthKeys } from '../../diagnostics/health/api';
import { editorKeys } from '../../pack-editor/api';
import { perfHistoryKeys } from '../../versioning/perf-history/api';

export const profileKeys = {
  /** Os perfis do pack (sob a chave dos Ajustes do teste). */
  list: (packId: PackId) => [...editorKeys.testSettings(packId), 'profiles'] as const,
};

export function useTestProfiles(packId: PackId, enabled = true) {
  return useQuery({
    ...commandQuery(profileKeys.list(packId), () => commands.testProfilesGet(packId)),
    staleTime: 0,
    enabled,
  });
}

/** Invalida tudo o que mostra os ajustes do teste do pack ou depende deles. */
function changed(packId: PackId) {
  return {
    invalidates: [
      editorKeys.testSettings(packId),
      diagnosticsKeys.report(packId),
      healthKeys.pack(packId),
      perfHistoryKeys.all(packId),
    ],
  } as const;
}

export function useCreateProfile(packId: PackId) {
  return useCommandMutation(
    ({ name, fields }: { name: string; fields: ProfileFields }) =>
      commands.testProfileCreate(packId, name, fields),
    changed(packId),
  );
}

export function useRenameProfile(packId: PackId) {
  return useCommandMutation(
    ({ id, name }: { id: string; name: string }) => commands.testProfileRename(packId, id, name),
    changed(packId),
  );
}

export function useDeleteProfile(packId: PackId) {
  return useCommandMutation(
    (id: string) => commands.testProfileDelete(packId, id),
    changed(packId),
  );
}

/**
 * Troca o perfil em uso. O `onError` daqui é da mutation e vale mesmo que quem a chamou já tenha
 * saído da tela (o menu ▾ fecha no clique); o de `mutate` não.
 */
export function useSelectProfile(
  packId: PackId,
  options: Pick<CommandMutationOptions<null, string>, 'onError'> = {},
) {
  return useCommandMutation((id: string) => commands.testProfileSelect(packId, id), {
    ...changed(packId),
    ...options,
  });
}

export function useSaveProfiles(packId: PackId) {
  return useCommandMutation(
    (profiles: TestProfile[]) => commands.testProfilesSave(packId, profiles),
    changed(packId),
  );
}
