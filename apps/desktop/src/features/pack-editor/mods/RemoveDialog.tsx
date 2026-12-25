/**
 * Confirmação de "Remover" (SPEC T06; protótipo `removeDialog`): o que sai do pack, como
 * cada item volta (CA-T06-08) e quem depende dos itens ("Estes mods dependem dele: …"). O
 * `items_remove_plan` traz a cadeia inteira pelo grafo da D-07 e as dependências que ficam sem uso
 * (P1-15), mostradas por `RemovalDetails`; as marcadas saem junto.
 */
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../../components/common/ConfirmDialog';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import {
  commands,
  type InventoryItem,
  type PackId,
  type Recovery,
} from '../../../lib/ipc/bindings';
import { commandQuery } from '../../../lib/ipc/query';
import { editorKeys, useRemovalPlan, useRemoveItems } from '../api';
import { RemovalDetails } from '../change-version/RemovalDetails';

export interface RemoveDialogProps {
  packId: PackId;
  /** Os itens a remover; `null` = fechado. */
  items: readonly InventoryItem[] | null;
  onClose: () => void;
  /** Depois de remover (limpa a seleção, fecha os detalhes). */
  onRemoved: (paths: string[]) => void;
}

/** A frase de um item só, conforme o jeito de voltar. */
const WAY_BACK = {
  history: 'mods.remover.volta',
  trash: 'mods.remover.voltaLixeira',
  addAgain: 'mods.remover.voltaAdicionar',
} as const satisfies Record<Recovery, string>;

/** O que sobrou de uma remoção que falhou depois de parte dos itens já ter saído. */
interface Leftover {
  items: InventoryItem[];
  /** Caminhos que já saíram do pack. */
  gone: string[];
}

export function RemoveDialog({ packId, items: requested, onClose, onRemoved }: RemoveDialogProps) {
  const { t } = useTranslation('editor');
  const { t: tv } = useTranslation('trocarVersao');
  const queryClient = useQueryClient();
  const [left, setLeft] = useState<Leftover | null>(null);
  const items = requested && (left?.items ?? requested);
  const paths = items ? items.map((item) => item.path) : null;
  // Dependências sem uso marcadas para sair junto (some com o diálogo).
  const [orphans, setOrphans] = useState<string[]>([]);
  const remove = useRemoveItems(packId);
  // Até saber o que sobrou: o plano dos caminhos que já saíram só daria erro.
  const [confirming, setConfirming] = useState(false);
  // Também depois do sucesso: a lista já mudou e o diálogo ainda não fechou.
  const removing = confirming || remove.isPending || remove.isSuccess;
  const plan = useRemovalPlan(packId, paths, removing);
  const count = items?.length ?? 0;
  const single = count === 1 ? items?.[0] : undefined;
  const singleName = single?.name ?? '';
  const dependents = plan.data?.dependents ?? [];
  const names = dependents.map((dependent) => dependent.name).join(', ');

  let description: string;
  if (plan.isPending) {
    description = t('mods.remover.carregando');
  } else if (dependents.length === 0) {
    description = t(plan.isError ? 'mods.remover.naoConferido' : 'mods.remover.semDependentes');
  } else if (single) {
    description = t('mods.remover.dependentesUm', { count: dependents.length, nomes: names });
  } else {
    description = t('mods.remover.dependentesVarios', { count: dependents.length, nomes: names });
  }

  const extra = orphans.filter((path) => plan.data?.orphans.some((orphan) => orphan.path === path));
  // As dependências sem uso marcadas também saem (o `.pw.toml` ou o arquivo local).
  const files = [...(plan.data?.targets.flatMap((target) => target.files) ?? []), ...extra];
  const total = count + extra.length;
  const ways = new Map(plan.data?.recovery.map((item) => [item.path, item.way]));
  const trashed = files.filter((file) => ways.get(file) === 'trash').length;
  const onlyWay = single ? ways.get(single.path) : undefined;

  let wayBack: string;
  if (!plan.data || plan.isError) {
    wayBack = t('mods.remover.voltaSemConferir');
  } else if (total > 1) {
    wayBack = t('mods.remover.voltaVarios');
    if (trashed > 0) {
      wayBack += ` ${t('mods.remover.voltaVariosLixeira', { count: trashed })}`;
    }
  } else {
    wayBack = t(onlyWay ? WAY_BACK[onlyWay] : 'mods.remover.voltaSemConferir');
  }

  /**
   * A remoção falhou e parte dos itens pode já ter saído (a Lixeira recusou um arquivo, ou o índice
   * não foi atualizado depois dela): o diálogo fica só com o que sobrou, para tentar de novo
   * funcionar. Se nada saiu, nada muda. Lê o inventário aqui porque o diálogo também abre em telas
   * que não mostram a lista.
   */
  const keepLeftover = async (sent: string[]) => {
    const inventory = await queryClient
      .query({
        ...commandQuery(editorKeys.inventory(packId), () => commands.inventoryList(packId)),
        staleTime: 0,
      })
      // Sem a lista, tudo fica como estava; quem explica a falha é o erro da remoção.
      .catch(() => null);
    const kept = inventory?.items.filter((item) => sent.includes(item.path)) ?? [];
    const gone = sent.filter((path) => !kept.some((item) => item.path === path));
    if (kept.length === 0 || gone.length === 0) return;
    setLeft({ items: kept, gone: [...(left?.gone ?? []), ...gone] });
    setOrphans([]);
  };
  return (
    <ConfirmDialog
      open={requested !== null}
      onOpenChange={(open) => {
        if (!open) {
          setOrphans([]);
          setLeft(null);
          // O diálogo continua montado: sem isto, a próxima remoção abriria com o plano parado.
          remove.reset();
          onClose();
        }
      }}
      title={
        single
          ? t('mods.remover.tituloUm', { name: singleName })
          : t('mods.remover.tituloVarios', { count })
      }
      description={description}
      confirmLabel={
        extra.length > 0
          ? tv('remover.confirmarComOrfas', { count: total })
          : single
            ? t('mods.remover.confirmarUm', { name: singleName })
            : t('mods.remover.confirmarVarios', { count })
      }
      confirmingLabel={t('mods.remover.removendo')}
      cancelLabel={t('mods.remover.manter')}
      onConfirm={async () => {
        if (!paths) return;
        const all = [...paths, ...extra];
        setConfirming(true);
        try {
          await remove.mutateAsync(all);
        } catch (error) {
          await keepLeftover(all);
          throw error;
        } finally {
          setConfirming(false);
        }
        setOrphans([]);
        onRemoved([...(left?.gone ?? []), ...all]);
      }}
    >
      {plan.isError && !removing ? (
        <ErrorPanel
          compact
          error={plan.error}
          onRetry={() => {
            void plan.refetch();
          }}
        />
      ) : null}
      {plan.data ? (
        <RemovalDetails plan={plan.data} orphans={extra} onOrphansChange={setOrphans} />
      ) : null}
      {files.length > 0 ? (
        <details className="disclosure">
          <summary>{t('mods.remover.arquivos')}</summary>
          <ul className="removelist">
            {files.map((file) => (
              <li key={file} className="path">
                {file}
                {ways.get(file) === 'trash' ? (
                  <span className="t-3"> ({t('mods.remover.vaiParaLixeira')})</span>
                ) : null}
              </li>
            ))}
          </ul>
        </details>
      ) : null}
      <p className="t-sm t-3">{wayBack}</p>
    </ConfirmDialog>
  );
}
