/**
 * Dados de Configurações (T21) e da primeira execução (T01): consultas e mutações sobre os
 * comandos `settings_*`, `secrets_*` e `logs_reveal_folder`.
 *
 * O backend devolve o estado novo em cada mutação; ele é gravado direto no cache, sem nova
 * leitura. As chaves nunca passam por aqui depois de salvas: a interface só conhece
 * `SecretsStatus` e `KeysOverview` (o final `••••xxxx` e o último teste; ARCHITECTURE §14). Elas
 * ficam sempre no cofre do sistema (ADR-0069).
 */
import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';

import {
  commands,
  type AppError,
  type KeysOverview,
  type SecretKind,
  type SecretsStatus,
  type Settings,
  type SettingsPatch,
  type SettingsStatus,
} from '../../lib/ipc/bindings';
import { commandQuery, useCommandMutation } from '../../lib/ipc/query';

/** O que a IA guarda no app (`aiKeys.app`, repetido para não importar a seção da IA aqui). */
export const AI_APP_KEY = ['app', 'ai'] as const;

export const settingsKeys = {
  settings: ['app', 'settings'] as const,
  status: ['app', 'settings', 'status'] as const,
  secrets: ['app', 'secrets'] as const,
  /** Cada chave com o final e o último teste, e o aviso da migração do `.env`. */
  overview: ['app', 'secrets', 'overview'] as const,
};

export const settingsQuery = commandQuery(settingsKeys.settings, commands.settingsGet);
export const settingsStatusQuery = commandQuery(settingsKeys.status, commands.settingsStatus);
export const secretsStatusQuery = commandQuery(settingsKeys.secrets, commands.secretsStatus);

export function useSettings() {
  return useQuery(settingsQuery);
}

export function useSettingsStatus() {
  return useQuery(settingsStatusQuery);
}

export function useSecretsStatus() {
  return useQuery(secretsStatusQuery);
}

export const keysOverviewQuery = commandQuery(settingsKeys.overview, commands.secretsOverview);

export function useKeysOverview() {
  return useQuery(keysOverviewQuery);
}

/**
 * As buscas de Adicionar guardam por 5 minutos o aviso de chave da CurseForge que falta ou foi
 * recusada: a chave mudou, elas são pedidas de novo quando a tela voltar. Sem esperar a
 * releitura, que usa a internet e não pode segurar o Salvar.
 */
function refreshPackSearches(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: ['pack'] });
}

/** Tenta de novo levar as chaves do `.env` antigo para o cofre (ADR-0069). */
export function useRetryKeysMigration() {
  const queryClient = useQueryClient();
  return useCommandMutation(() => commands.secretsMigrationRetry(), {
    onSuccess: async (overview: KeysOverview) => {
      queryClient.setQueryData(settingsKeys.overview, overview);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: settingsKeys.secrets, exact: true }),
        queryClient.invalidateQueries({ queryKey: AI_APP_KEY }),
      ]);
    },
    // A chave da CurseForge pode estar entre as que foram para o cofre.
    onSettled: () => {
      refreshPackSearches(queryClient);
    },
  });
}

/** Altera configurações (`SettingsPatch`). Gravar também encerra a primeira execução. */
export function useUpdateSettings() {
  const queryClient = useQueryClient();
  return useCommandMutation((patch: SettingsPatch) => commands.settingsUpdate(patch), {
    invalidates: [settingsKeys.status],
    onSuccess: (settings: Settings) => {
      queryClient.setQueryData(settingsKeys.settings, settings);
    },
  });
}

/** Abre o diálogo nativo de pasta; `null` quando o usuário desiste. */
export function useChoosePacksDir() {
  const queryClient = useQueryClient();
  return useCommandMutation(() => commands.settingsChoosePacksDir(), {
    onSuccess: async (status: SettingsStatus | null) => {
      if (status) {
        queryClient.setQueryData(settingsKeys.status, status);
        // Só o `settings.json`: a chave do estado começa igual e já está atualizada.
        await queryClient.invalidateQueries({ queryKey: settingsKeys.settings, exact: true });
      }
    },
  });
}

function useSecretsMutation<V>(
  command: (variables: V) => ReturnType<typeof commands.secretsStatus>,
  kindOf: (variables: V) => SecretKind,
) {
  const queryClient = useQueryClient();
  return useCommandMutation(command, {
    // A variável pode ser a chave inteira, que não fica na memória do Query (QUALITY §9): sai
    // assim que nenhum componente usa a gravação, e não 5 minutos depois.
    gcTime: 0,
    onSuccess: async (status: SecretsStatus) => {
      queryClient.setQueryData(settingsKeys.secrets, status);
      // As chaves dos provedores mudam o "tem chave", o provedor das conversas novas e os
      // modelos da IA (D-18; ADR-0070); o final e o teste da chave mudam também.
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: settingsKeys.overview }),
        queryClient.invalidateQueries({ queryKey: AI_APP_KEY }),
      ]);
    },
    // Uma falha no meio pode ter mudado parte do estado: relê do disco (regra do disco como
    // verdade).
    onError: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: settingsKeys.secrets }),
        queryClient.invalidateQueries({ queryKey: AI_APP_KEY }),
      ]),
    onSettled: (_status, _error, variables) => {
      if (kindOf(variables) === 'curseforge') refreshPackSearches(queryClient);
    },
  });
}

export function useSetSecret() {
  return useSecretsMutation(
    ({ kind, value }: { kind: SecretKind; value: string }) => commands.secretsSet(kind, value),
    ({ kind }) => kind,
  );
}

export function useRemoveSecret() {
  return useSecretsMutation(
    (kind: SecretKind) => commands.secretsRemove(kind),
    (kind) => kind,
  );
}

/**
 * Testa uma chave. O resultado fica gravado (funcionou ou recusada) e muda o provedor das
 * conversas novas (ADR-0070): relê a visão das chaves e a IA ao terminar, dando certo ou não.
 */
export function useTestSecret() {
  const queryClient = useQueryClient();
  return useCommandMutation((kind: SecretKind) => commands.secretsTest(kind), {
    invalidates: [settingsKeys.overview, AI_APP_KEY],
    onSettled: (_result, _error, kind) => {
      if (kind === 'curseforge') refreshPackSearches(queryClient);
    },
  });
}

export function useRevealLogsFolder() {
  return useCommandMutation(() => commands.logsRevealFolder());
}

/** Regra do nome do jogador no perfil offline (a mesma do `SettingsPatch` no Rust). */
export const PLAYER_NAME_PATTERN = /^[A-Za-z0-9_]{3,16}$/;

export function isValidPlayerName(name: string): boolean {
  return PLAYER_NAME_PATTERN.test(name);
}

/** Motivo de uma pasta recusada por `settings_choose_packs_dir`, quando for o caso. */
export function packsDirProblem(error: AppError | null): string | null {
  if (
    error?.code.domain === 'app' &&
    error.code.code === 'SETTINGS_INVALID' &&
    error.params.field === 'packsDir'
  ) {
    return error.params.reason ?? null;
  }
  return null;
}

/**
 * As chaves de "Mods e publicação" em Chaves e contas e da primeira execução, na ordem da tela.
 * As dos provedores do Sculk (Gemini, OpenAI e Claude; ADR-0060) vêm depois, na ordem de
 * preferência (ADR-0070), e no passo da IA das boas-vindas (D-18).
 */
export type OwnSecretKind = Extract<SecretKind, 'curseforge' | 'github'>;

export const SECRET_KINDS: readonly OwnSecretKind[] = ['curseforge', 'github'];
