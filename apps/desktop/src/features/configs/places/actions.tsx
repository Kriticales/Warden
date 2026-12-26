/**
 * As ações da seção Configs com as três origens (SPEC T12; ADR-0067 e ADR-0172), num lugar só para
 * a árvore, a faixa do editor, o painel Detalhes e o Comparar: **Trazer para o pack**, **Tirar do
 * pack…**, **Voltar ao do pack**, **Marcar como pessoal** e **Deixar de ser pessoal…**. Confirmam
 * antes: trazer vários de uma vez, tirar do pack e mudar o que é pessoal.
 */
import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../../components/common/ConfirmDialog';
import { showToast } from '../../../components/ui/toast';
import type { PackId, PlacedConfig } from '../../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../../lib/ipc/errors';
import { baseName } from '../model';
import { hasNoEditor } from './model';
import {
  keptInVersions,
  useBring,
  useBringMany,
  useMarkPersonal,
  useRevert,
  useTakeOut,
  useUnmarkPersonal,
} from './api';

/** Vários arquivos de uma vez: os de uma pasta (`folder`) ou os do grupo "Só no teste" (`null`). */
export interface Batch {
  folder: string | null;
  files: PlacedConfig[];
}

/** O que "Tirar do pack…" vai confirmar. */
interface TakingOut {
  /** A pasta escolhida; `null`: um arquivo só. */
  folder: string | null;
  files: PlacedConfig[];
  /** Sem teste local, quantos são apagados sem estar em nenhuma versão salva; `null`: há teste. */
  lost: number | null;
}

export interface PlaceActions {
  /** Trazer o arquivo inteiro (sem `keys`) ou só essas chaves para o pack. */
  bring: (path: string, keys?: string[]) => void;
  /** Trazer vários arquivos inteiros (confirma antes). Os que o pack não leva ficam de fora. */
  bringMany: (batch: Batch) => void;
  /** Tirar do pack um arquivo ou uma pasta (confirma antes). */
  takeOut: (files: PlacedConfig[], folder?: string) => void;
  /** Voltar o teste ao do pack: o arquivo inteiro ou só essas chaves. */
  revert: (path: string, keys?: string[]) => void;
  /** O que está sendo trazido agora (`caminho` ou `caminho|chave`). */
  busy: string | null;
  markPersonal: (file: PlacedConfig) => void;
  unmarkPersonal: (file: PlacedConfig) => void;
  /** Os diálogos de confirmação (montar uma vez na página). */
  dialogs: ReactNode;
}

function busyKey(path: string, keys?: string[]): string {
  return keys?.length === 1 ? `${path}|${keys[0] ?? ''}` : path;
}

export interface PlaceActionsOptions {
  /** A instância de teste existe. */
  testAvailable: boolean;
  /**
   * Depois de marcar como pessoal ou tirar do pack: os arquivos já não estão no pack. `inTest`: há
   * uma cópia no teste local para abrir.
   */
  onLeftPack: (files: PlacedConfig[], inTest: boolean) => void;
  /**
   * Depois de deixar de ser pessoal: o arquivo ficou no teste local (ou no pack, se estava lá ou se
   * só a lista do pack o mostra).
   */
  onUnmarked: (file: PlacedConfig) => void;
}

export function usePlaceActions(
  packId: PackId,
  { testAvailable, onLeftPack, onUnmarked }: PlaceActionsOptions,
): PlaceActions {
  const { t } = useTranslation('configs');
  const bringMutation = useBring(packId);
  const bringManyMutation = useBringMany(packId);
  const takeOutMutation = useTakeOut(packId);
  const revertMutation = useRevert(packId);
  const mark = useMarkPersonal(packId);
  const unmark = useUnmarkPersonal(packId);
  const [busy, setBusy] = useState<string | null>(null);
  const [marking, setMarking] = useState<PlacedConfig | null>(null);
  const [unmarking, setUnmarking] = useState<PlacedConfig | null>(null);
  const [bringing, setBringing] = useState<Batch | null>(null);
  const [taking, setTaking] = useState<TakingOut | null>(null);

  const bring = (path: string, keys?: string[]) => {
    setBusy(busyKey(path, keys));
    bringMutation.mutate(
      { path, keys: keys ?? null },
      {
        onSuccess: () => {
          showToast({ kind: 'ok', title: t('faixa.trazidoToast', { arquivo: baseName(path) }) });
        },
        onSettled: () => {
          setBusy(null);
        },
      },
    );
  };
  const revert = (path: string, keys?: string[]) => {
    const key = busyKey(path, keys);
    setBusy(key);
    // Pela promessa, e não pelo `mutate`, que só avisa o fim da última chamada. O `config_revert`
    // não abre operação: sem este aviso, a falha não apareceria em lugar nenhum.
    revertMutation
      .mutateAsync({ path, keys: keys ?? null })
      .then(
        () => {
          showToast({ kind: 'ok', title: t('faixa.voltouToast', { arquivo: baseName(path) }) });
        },
        (error: unknown) => {
          showToast({ kind: 'danger', title: appErrorMessage(toAppError(error)) });
        },
      )
      .finally(() => {
        setBusy((current) => (current === key ? null : current));
      });
  };

  const takeOut = async (files: PlacedConfig[], folder: string | null) => {
    let lost: number | null = null;
    if (!testAvailable) {
      const paths = files.map((file) => file.path);
      // Sem conseguir perguntar, nenhum conta como guardado: a confirmação avisa do pior caso.
      const kept = await keptInVersions(packId, paths).catch((): string[] => []);
      lost = files.length - kept.length;
    }
    setTaking({ folder, files, lost });
  };
  const takingText = ({ files, lost }: TakingOut): string => {
    const count = files.length;
    if (lost === null) {
      const text = t('tirar.texto', { count });
      return files.some((file) => file.differs) ? `${text} ${t('tirar.difere')}` : text;
    }
    const way =
      lost === 0
        ? t('tirar.volta', { count })
        : lost === count
          ? t('tirar.naoVolta', { count })
          : t('tirar.naoVoltaParte', { count: lost });
    return `${t('tirar.semTeste', { count })} ${way}`;
  };
  const takenToast = ({ folder, files, lost }: TakingOut): string => {
    const count = files.length;
    const [first] = files;
    if (lost !== null) return t('tirar.toastApagado', { count });
    return folder === null && first
      ? t('tirar.toast', { arquivo: baseName(first.path) })
      : t('tirar.toastVarios', { count });
  };
  const bringable = (bringing?.files ?? []).filter((file) => file.bringable);
  const leftOut = (bringing?.files.length ?? 0) - bringable.length;

  const dialogs = (
    <>
      <ConfirmDialog
        open={taking !== null}
        onOpenChange={(open) => {
          if (!open) setTaking(null);
        }}
        title={
          taking === null
            ? ''
            : taking.folder === null
              ? t('tirar.titulo', { arquivo: baseName(taking.files[0]?.path ?? '') })
              : t('tirar.tituloPasta', { count: taking.files.length, pasta: taking.folder })
        }
        description={taking === null ? '' : takingText(taking)}
        confirmLabel={taking?.lost ? t('tirar.confirmarApagar') : t('tirar.confirmar')}
        destructive={taking !== null && taking.lost !== null}
        onConfirm={async () => {
          if (!taking) return;
          const taken = taking;
          await takeOutMutation.mutateAsync({
            paths: taken.files.map((file) => file.path),
            deleteWithoutTest: taken.lost !== null,
          });
          setTaking(null);
          showToast({ kind: 'ok', title: takenToast(taken) });
          onLeftPack(taken.files, taken.lost === null);
        }}
      />
      <ConfirmDialog
        open={bringing !== null}
        onOpenChange={(open) => {
          if (!open) setBringing(null);
        }}
        title={
          bringing === null
            ? ''
            : bringing.folder === null
              ? t('trazer.tituloGrupo', { count: bringable.length })
              : t('trazer.tituloPasta', { count: bringable.length, pasta: bringing.folder })
        }
        description={
          leftOut > 0
            ? `${t('trazer.texto', { count: bringable.length })} ${t('trazer.deFora', { count: leftOut })}`
            : t('trazer.texto', { count: bringable.length })
        }
        confirmLabel={t('trazer.confirmar')}
        destructive={false}
        onConfirm={async () => {
          const paths = bringable.map((file) => file.path);
          await bringManyMutation.mutateAsync(paths);
          setBringing(null);
          showToast({ kind: 'ok', title: t('trazer.toast', { count: paths.length }) });
        }}
      />
      <ConfirmDialog
        open={marking !== null}
        onOpenChange={(open) => {
          if (!open) setMarking(null);
        }}
        title={t('pessoal.marcarTitulo', { arquivo: marking ? baseName(marking.path) : '' })}
        description={
          marking?.inPack
            ? `${t('pessoal.marcarTexto')} ${t('pessoal.marcarTextoPack')}`
            : t('pessoal.marcarTexto')
        }
        confirmLabel={t('pessoal.marcarConfirmar')}
        destructive={marking?.inPack ?? false}
        onConfirm={async () => {
          if (!marking) return;
          const file = marking;
          await mark.mutateAsync(file.path);
          setMarking(null);
          showToast({
            kind: 'ok',
            title: t('pessoal.marcadoToast', { arquivo: baseName(file.path) }),
          });
          onLeftPack([file], file.inTest);
        }}
      />
      <ConfirmDialog
        open={unmarking !== null}
        onOpenChange={(open) => {
          if (!open) setUnmarking(null);
        }}
        title={t('pessoal.desmarcarTitulo', {
          arquivo: unmarking ? baseName(unmarking.path) : '',
        })}
        description={
          unmarking?.packOnly
            ? t('pessoal.desmarcarTextoPack')
            : hasNoEditor(unmarking ?? undefined)
              ? t('pessoal.desmarcarTextoGuardado')
              : t('pessoal.desmarcarTexto')
        }
        confirmLabel={t('pessoal.desmarcarConfirmar')}
        destructive={false}
        onConfirm={async () => {
          if (!unmarking) return;
          const file = unmarking;
          await unmark.mutateAsync(file.path);
          setUnmarking(null);
          showToast({
            kind: 'ok',
            title: t('pessoal.desmarcadoToast', { arquivo: baseName(file.path) }),
          });
          onUnmarked(file);
        }}
      />
    </>
  );

  return {
    bring,
    bringMany: setBringing,
    takeOut: (files, folder) => {
      void takeOut(files, folder ?? null);
    },
    revert,
    busy,
    markPersonal: setMarking,
    unmarkPersonal: setUnmarking,
    dialogs,
  };
}
