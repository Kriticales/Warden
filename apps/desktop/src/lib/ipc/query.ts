/**
 * Wrappers de TanStack Query sobre os comandos gerados (ARCHITECTURE §18).
 *
 * Os comandos do `bindings.ts` devolvem `{ status, data | error }`; aqui o resultado vira dado
 * ou `CommandError` (com o `AppError`), que é o que as telas mostram com `ErrorPanel`.
 *
 * Regra do disco como verdade: mutations não fazem atualização otimista de dados do pack;
 * invalidam as chaves indicadas ao terminar (com sucesso ou não, porque uma escrita pode ter
 * mudado parte do pack antes de falhar).
 */
import {
  queryOptions,
  useMutation,
  useQueryClient,
  type QueryKey,
  type UseMutationOptions,
} from '@tanstack/react-query';

import type { AppError } from './bindings';
import { CommandError, unwrap, type CommandResult } from './result';

/** Opções de query para um comando: `useQuery(commandQuery(['app', 'info'], commands.appInfo))`. */
export function commandQuery<T, K extends QueryKey>(
  queryKey: K,
  command: () => Promise<CommandResult<T>>,
) {
  return queryOptions({
    queryKey,
    queryFn: async () => unwrap(await command()),
  });
}

/** Aproveita a leitura em andamento, em vez de descartá-la e começar outra. */
const JOIN_READING = { cancelRefetch: false } as const;

/** Opções de `useCommandMutation`, sem `mutationFn` (vem do comando). */
export type CommandMutationOptions<T, V> = Omit<
  UseMutationOptions<T, CommandError, V>,
  'mutationFn'
> & {
  /** Chaves a invalidar quando a mutation termina, com sucesso ou erro. */
  invalidates?: readonly QueryKey[];
  /**
   * Chaves de área que o comando já avisa por `pack-changed` quando dá certo; ficam só aqui, fora
   * de `invalidates`. O evento começa a releitura e a mutation se junta a ela, em vez de descartá-la
   * e ler tudo de novo. Em erro o comando pode não ter avisado: vale a invalidação comum. Só para
   * comando que emite o evento: sem ele, ficaria na tela uma leitura começada antes da gravação.
   */
  announcedKeys?: readonly QueryKey[];
  /**
   * A mutation só termina depois de as consultas invalidadas serem relidas (padrão). `false` relê
   * em segundo plano: para quando há consultas de rede entre elas (a busca de Adicionar), que não
   * podem segurar uma gravação que já terminou. Uma lista de chaves (exatas) espera só essas
   * consultas e relê as outras em segundo plano: para um controle que mostra o valor lido por elas.
   */
  waitForInvalidation?: boolean | readonly QueryKey[];
};

/**
 * Mutation de um comando. O erro é sempre `CommandError` (com `appError`); as chaves de
 * `invalidates` e `announcedKeys` são invalidadas ao terminar, e a releitura faz parte da espera
 * (`waitForInvalidation` muda o que se espera).
 */
export function useCommandMutation<T, V>(
  command: (variables: V) => Promise<CommandResult<T>>,
  {
    invalidates = [],
    announcedKeys = [],
    waitForInvalidation = true,
    onSettled,
    ...options
  }: CommandMutationOptions<T, V> = {},
) {
  const queryClient = useQueryClient();
  return useMutation<T, CommandError, V>({
    ...options,
    mutationFn: async (variables) => unwrap(await command(variables)),
    onSettled: async (...args) => {
      const [, error] = args;
      const reread = Promise.all([
        ...invalidates.map((queryKey) => queryClient.invalidateQueries({ queryKey })),
        ...announcedKeys.map((queryKey) =>
          error === null
            ? queryClient.invalidateQueries({ queryKey }, JOIN_READING)
            : queryClient.invalidateQueries({ queryKey }),
        ),
      ]);
      if (waitForInvalidation === true) {
        await reread;
      } else if (waitForInvalidation !== false) {
        // Pela invalidação, e não por `refetchQueries`: durante a primeira leitura, só ela espera
        // a repetição (ADR-0150). `exact`, porque uma chave pode ser o começo de outras.
        await Promise.all(
          waitForInvalidation.map((queryKey) =>
            queryClient.invalidateQueries({ queryKey, exact: true }, JOIN_READING),
          ),
        );
      }
      await onSettled?.(...args);
    },
  });
}

/** O `AppError` de um erro de query ou mutation, quando houver. */
export function commandError(error: unknown): AppError | null {
  return error instanceof CommandError ? error.appError : null;
}
