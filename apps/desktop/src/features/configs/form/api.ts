/**
 * Dados do formulário de configs (C-04): o formulário do texto atual (`config_form`), a edição
 * pelo formulário (`config_form_apply`), "Não substituir se o jogador já tiver"
 * (`config_preserve`, `config_set_preserve`) e "Copiar para defaultconfigs/"
 * (`config_copy_to_defaultconfigs`).
 *
 * O formulário é calculado do texto que está no editor (com as alterações não salvas), então a
 * chave da query leva o texto; com a query desligada (modo Texto), a chave não o leva, para não
 * guardar uma cópia do arquivo a cada tecla. A edição não grava nada: devolve o texto novo, que o
 * editor grava pelo caminho de sempre. As duas ações que gravam no pack invalidam tudo do pack (a
 * árvore de arquivos, a linha e a lista de Meus packs, a prévia de Exportar e o Histórico).
 */
import { keepPreviousData, useQuery } from '@tanstack/react-query';

import { READ_ON_WINDOW_FOCUS } from '../../../app/window-focus';
import { commands, type ConfigForm, type FormEdit, type PackId } from '../../../lib/ipc/bindings';
import { queryKeys } from '../../../lib/ipc/keys';
import { commandQuery, useCommandMutation } from '../../../lib/ipc/query';
import { packsKeys } from '../../packs/api';
import { configsKeys } from '../api';

export const formKeys = {
  form: (packId: PackId, path: string, text: string | null) =>
    [...configsKeys.all(packId), 'form', path, text] as const,
  preserve: (packId: PackId, path: string) =>
    [...configsKeys.all(packId), 'preserve', path] as const,
};

/**
 * Com `select`, o TanStack Query compara o formulário novo com o que está na tela, embora o texto
 * (e a chave da consulta) seja outro, e os campos iguais continuam sendo os mesmos objetos: uma
 * edição só refaz a linha dela.
 */
const keepSameFields = (form: ConfigForm): ConfigForm => form;

export function useConfigForm(packId: PackId, path: string, text: string, enabled: boolean) {
  return useQuery({
    ...commandQuery(formKeys.form(packId, path, enabled ? text : null), () =>
      commands.configForm(packId, path, text),
    ),
    select: keepSameFields,
    // Enquanto o formulário do texto novo chega, os campos continuam na tela.
    placeholderData: keepPreviousData,
    staleTime: 30_000,
    // A chave leva o texto inteiro (até 2 MB): formulários de textos antigos saem logo do cache.
    gcTime: 10_000,
    enabled,
  });
}

export interface ApplyRequest {
  path: string;
  text: string;
  edits: FormEdit[];
}

/** Aplica as edições ao texto; devolve o texto novo (nada é gravado). */
export function useFormApply() {
  return useCommandMutation(({ path, text, edits }: ApplyRequest) =>
    commands.configFormApply(path, text, edits),
  );
}

export function usePreserve(packId: PackId, path: string, enabled: boolean) {
  return useQuery({
    ...commandQuery(formKeys.preserve(packId, path), () => commands.configPreserve(packId, path)),
    staleTime: 0,
    refetchOnWindowFocus: 'always',
    meta: READ_ON_WINDOW_FOCUS,
    enabled,
  });
}

/** Tudo o que mostra o pack: a seção inteira, a linha e a lista de Meus packs. */
function packWide(packId: PackId) {
  return [queryKeys.pack(packId), packsKeys.row(packId), packsKeys.list];
}

export function useSetPreserve(packId: PackId) {
  return useCommandMutation(
    ({ path, preserve }: { path: string; preserve: boolean }) =>
      commands.configSetPreserve(packId, path, preserve),
    { invalidates: packWide(packId) },
  );
}

export function useCopyToDefaultconfigs(packId: PackId) {
  return useCommandMutation(
    ({ path, overwrite }: { path: string; overwrite: boolean }) =>
      commands.configCopyToDefaultconfigs(packId, path, overwrite),
    { invalidates: packWide(packId) },
  );
}
