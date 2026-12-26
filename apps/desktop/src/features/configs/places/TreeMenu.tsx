/**
 * O menu ⋯ da árvore da seção Configs (SPEC T12; ADR-0172), o mesmo pelo botão, pelo clique
 * direito e por Shift+F10. Só oferece o que vale para a linha:
 *
 * - arquivo só no teste: Trazer para o pack (se o pack o leva) e Marcar como pessoal;
 * - arquivo no pack: Tirar do pack… e Marcar como pessoal, se o app o mostra também no teste (senão
 *   ele sumiria da lista, e a linha não tem menu);
 * - preferência pessoal: Deixar de ser pessoal…;
 * - pasta: trazer ou tirar a pasta inteira; grupo "Só no teste": Trazer todas para o pack….
 *
 * Pasta e grupo agem nos arquivos que a árvore mostra: com um filtro ligado, só nos filtrados, que
 * são os que o número da linha conta.
 */
import { Lock, Package, PackageMinus } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { MenuItem } from '../../../components/ui/menu';
import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { baseName } from '../model';
import type { PlaceActions } from './actions';
import { canMarkPersonal } from './model';

/** A linha de que o menu trata. */
export type MenuTarget =
  | { kind: 'file'; file: PlacedConfig }
  /**
   * Uma pasta do grupo "No pack" ou "Só no teste", com os arquivos dela e das subpastas.
   * Se um deles pode sair do pack, todos podem: quem decide é a primeira pasta do caminho.
   */
  | { kind: 'dir'; place: 'pack' | 'test'; path: string; files: PlacedConfig[] }
  /** O cabeçalho "Só no teste". */
  | { kind: 'testGroup'; files: PlacedConfig[] };

export interface TreeMenuItemsProps {
  target: MenuTarget;
  /** Caminho do arquivo com alterações não salvas. */
  dirty: string | null;
  actions: PlaceActions;
}

export function TreeMenuItems({ target, dirty, actions }: TreeMenuItemsProps) {
  const { t } = useTranslation('configs');

  if (target.kind === 'testGroup') {
    return (
      <MenuItem
        icon={Package}
        onSelect={() => {
          actions.bringMany({ folder: null, files: target.files });
        }}
      >
        {t('trazer.acaoGrupo')}
      </MenuItem>
    );
  }

  if (target.kind === 'dir') {
    if (target.place === 'test') {
      return (
        <MenuItem
          icon={Package}
          onSelect={() => {
            actions.bringMany({ folder: target.path, files: target.files });
          }}
        >
          {t('trazer.acaoPasta')}
        </MenuItem>
      );
    }
    const unsaved = target.files.find((file) => file.path === dirty);
    return (
      <MenuItem
        icon={PackageMinus}
        disabled={unsaved !== undefined}
        description={
          unsaved ? t('tirar.salveAntes', { arquivo: baseName(unsaved.path) }) : undefined
        }
        onSelect={() => {
          actions.takeOut(target.files, target.path);
        }}
      >
        {t('tirar.acaoPasta')}
      </MenuItem>
    );
  }

  const { file } = target;
  if (file.place === 'personal') {
    return (
      <MenuItem
        icon={Lock}
        onSelect={() => {
          actions.unmarkPersonal(file);
        }}
      >
        {t('pessoal.desmarcar')}
      </MenuItem>
    );
  }
  // O arquivo sairia do pack sem o que ainda não foi salvo.
  const saveFirst = file.place === 'pack' && dirty === file.path;
  return (
    <>
      {file.removable ? (
        <MenuItem
          icon={PackageMinus}
          disabled={saveFirst}
          description={
            saveFirst ? t('tirar.salveAntes', { arquivo: baseName(file.path) }) : undefined
          }
          onSelect={() => {
            actions.takeOut([file]);
          }}
        >
          {t('tirar.acao')}
        </MenuItem>
      ) : file.place === 'test' && file.bringable ? (
        <MenuItem
          icon={Package}
          onSelect={() => {
            actions.bring(file.path);
          }}
        >
          {t('faixa.trazerArquivo')}
        </MenuItem>
      ) : null}
      {canMarkPersonal(file) ? (
        <MenuItem
          icon={Lock}
          disabled={saveFirst}
          description={saveFirst ? t('pessoal.salveAntes') : undefined}
          onSelect={() => {
            actions.markPersonal(file);
          }}
        >
          {t('pessoal.marcar')}
        </MenuItem>
      ) : null}
    </>
  );
}
