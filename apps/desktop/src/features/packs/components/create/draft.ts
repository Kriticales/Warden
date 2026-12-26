/**
 * O rascunho do assistente Criar pack e a leitura dos erros da etapa "Nome e pasta".
 */
import type { TFunction } from 'i18next';

import type { AppError, Loader } from '../../../../lib/ipc/bindings';
import type { InitialChoice } from '../../create/initial-mods/model';

export interface Draft {
  name: string;
  /** Em branco: o Rust usa o nome do jogador configurado. */
  author: string;
  description: string;
  /** `null` = `<pasta dos packs>\<nome-em-minúsculas-com-hífens>`. */
  destination: string | null;
  minecraft: string | null;
  /** `null` = Nenhum (vanilla). */
  loader: Loader | null;
  loaderVersion: string | null;
  /** O loader já foi escolhido (ou pré-selecionado) para a versão do Minecraft atual. */
  loaderReady: boolean;
  /** Mods iniciais e kit (etapa 4); `null` até a etapa carregar a oferta e preencher o padrão. */
  initial: InitialChoice | null;
}

/** O que há de errado no nome ou na pasta, com a chave do texto em `packs.criar`. */
export type CheckProblem =
  | { field: 'name'; key: 'nome.vazio' | 'nome.longo' | 'nome.invalido' }
  | { field: 'path'; key: 'pasta.cheia' | 'pasta.relativa' }
  /** `pack`: o pack de Meus packs que usa (ou usava) a pasta. */
  | { field: 'path'; key: 'pasta.registrada'; pack: string };

/**
 * Lê o erro de `pack_create_check` (ou de `pack_create`) como um problema de campo. Outros
 * erros (disco, permissão) voltam `null` e aparecem no painel de erro comum.
 */
export function checkProblem(error: AppError | null, name = ''): CheckProblem | null {
  if (error?.code.domain !== 'project') return null;
  if (error.code.code === 'DESTINATION_NOT_EMPTY') {
    return { field: 'path', key: 'pasta.cheia' };
  }
  if (error.code.code === 'ALREADY_REGISTERED' && error.params.name !== undefined) {
    return { field: 'path', key: 'pasta.registrada', pack: error.params.name };
  }
  if (error.code.code !== 'INVALID_INPUT') return null;
  if (error.params.field === 'path') return { field: 'path', key: 'pasta.relativa' };
  if (error.params.field !== 'name') return null;
  const trimmed = name.trim();
  if (trimmed === '') return { field: 'name', key: 'nome.vazio' };
  // Conta caracteres como o Rust (`chars().count()`), não unidades UTF-16.
  if (Array.from(trimmed).length > 64) return { field: 'name', key: 'nome.longo' };
  return { field: 'name', key: 'nome.invalido' };
}

/** O texto do problema, para o campo a que ele pertence. */
export function checkProblemText(t: TFunction<'packs'>, problem: CheckProblem): string {
  return problem.key === 'pasta.registrada'
    ? t('criar.pasta.registrada', { pack: problem.pack })
    : t(`criar.${problem.key}`);
}

/**
 * A pré-seleção do loader recomendado, que a etapa Loader grava sozinha quando as listas chegam.
 * Só vale enquanto ninguém escolheu nesta versão do Minecraft: o efeito que a grava pode rodar
 * logo depois de um clique, com o rascunho da renderização anterior, e esse clique não pode ser
 * desfeito. Por isso a decisão é tomada sobre o rascunho atual.
 */
export function preselectLoader(
  draft: Draft,
  loader: Loader | null,
  loaderVersion: string | null,
): Draft {
  if (draft.loaderReady) return draft;
  return { ...draft, loader, loaderVersion, loaderReady: true, initial: null };
}
