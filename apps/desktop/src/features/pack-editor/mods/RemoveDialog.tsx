/**
 * Confirmação de "Remover" (SPEC T06; protótipo `removeDialog`): o que sai do pack, como
 * cada item volta (CA-T06-08) e quem depende dos itens ("Estes mods dependem dele: …"). O
 * `items_remove_plan` traz a cadeia inteira pelo grafo da D-07 e as dependências que ficam sem uso
 * (P1-15), mostradas por `RemovalDetails`; as marcadas saem junto.
 */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../../components/common/ConfirmDialog';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import type { InventoryItem, PackId, Recovery } from '../../../lib/ipc/bindings';
import { useRemovalPlan, useRemoveItems } from '../api';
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

export function RemoveDialog({ packId, items, onClose, onRemoved }: RemoveDialogProps) {
  const { t } = useTranslation('editor');
  const { t: tv } = useTranslation('trocarVersao');
  const paths = items ? items.map((item) => item.path) : null;
  // Dependências sem uso marcadas para sair junto (some com o diálogo).
  const [orphans, setOrphans] = useState<string[]>([]);
  const remove = useRemoveItems(packId);
  // Também depois do sucesso: a lista já mudou e o diálogo ainda não fechou.
  const removing = remove.isPending || remove.isSuccess;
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
  return (
    <ConfirmDialog
      open={items !== null}
      onOpenChange={(open) => {
        if (!open) {
          setOrphans([]);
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
        await remove.mutateAsync(all);
        setOrphans([]);
        onRemoved(all);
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
