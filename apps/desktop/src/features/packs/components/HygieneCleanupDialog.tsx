/**
 * Diálogo "Limpar N arquivos" da higiene de um pack aberto, o mesmo no aviso do cabeçalho e em
 * Exportar: a tabela, com tudo marcado menos os mundos e as capturas de tela, e a limpeza, com
 * ponto de segurança antes (ADR-0081).
 * Abrir pack não usa este: lá o Limpar vem depois de registrar o pack, no mesmo diálogo.
 */
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogClose, DialogContent } from '../../../components/ui/dialog';
import { showToast } from '../../../components/ui/toast';
import type { HygieneFinding, PackId } from '../../../lib/ipc/bindings';
import { useHygieneFix } from '../api';
import { startsUnchecked } from '../lib/hygiene';
import { HygieneTable } from './HygieneTable';

export interface HygieneCleanupDialogProps {
  packId: PackId;
  /** Os achados de agora: a lista pode ser relida com o diálogo aberto. */
  items: readonly HygieneFinding[];
  open: boolean;
  onClose: () => void;
  /** Título enquanto há itens; sem ele (ou sem itens), "Limpar a pasta do pack". */
  title?: string;
  /** Onde a falha aparece em relação à tabela. */
  errorPosition: 'above' | 'below';
}

export function HygieneCleanupDialog({
  packId,
  items,
  open,
  onClose,
  title,
  errorPosition,
}: HygieneCleanupDialogProps) {
  // A mutation fica aqui, fora do conteúdo: o resultado chega mesmo que a releitura mude a lista.
  const fix = useHygieneFix();
  // Sem itens não há o que limpar, mas uma limpeza em andamento ou que falhou continua na tela.
  const visible = open && (items.length > 0 || fix.isPending || fix.isError);
  useEffect(() => {
    // Fecha de vez: um item que apareça depois não pode reabrir o diálogo sozinho.
    if (open && !visible) onClose();
  }, [open, visible, onClose]);
  return (
    <Dialog
      open={visible}
      onOpenChange={(next) => {
        // Enquanto limpa, não fecha: uma falha precisa aparecer.
        if (next || fix.isPending) return;
        // Ao reabrir, a falha antiga não volta.
        fix.reset();
        onClose();
      }}
    >
      {visible ? (
        <CleanupContent
          packId={packId}
          items={items}
          fix={fix}
          title={title}
          errorPosition={errorPosition}
          onDone={onClose}
        />
      ) : null}
    </Dialog>
  );
}

function CleanupContent({
  packId,
  items,
  fix,
  title,
  errorPosition,
  onDone,
}: {
  packId: PackId;
  items: readonly HygieneFinding[];
  fix: ReturnType<typeof useHygieneFix>;
  title: string | undefined;
  errorPosition: 'above' | 'below';
  onDone: () => void;
}) {
  const { t } = useTranslation(['packs', 'exportar', 'comum']);
  // Só o que a pessoa marcou ou desmarcou, e não o que está marcado: a lista é relida com o
  // diálogo aberto, e a escolha dela não pode se perder. O resto, também um item novo, segue o
  // padrão (SPEC T04).
  const [choices, setChoices] = useState<ReadonlyMap<string, boolean>>(() => new Map());
  const selected = new Set(
    items
      .filter((item) => choices.get(item.path) ?? !startsUnchecked(item))
      .map((item) => item.path),
  );

  const select = (next: ReadonlySet<string>) => {
    const changed = new Map(choices);
    for (const { path } of items) {
      if (next.has(path) !== selected.has(path)) changed.set(path, next.has(path));
    }
    setChoices(changed);
  };

  const clean = (paths: string[]) => {
    // `mutateAsync`, e não o `onSuccess` do `mutate`: a promessa resolve mesmo que este
    // componente já tenha saído da tela, e o aviso aparece.
    fix.mutateAsync({ packId, paths }).then(
      (deleted) => {
        // Vazio: o que foi pedido já tinha saído da pasta e do índice, por outro programa ou na
        // tentativa que falhou.
        if (deleted.length > 0) {
          showToast({ kind: 'ok', title: t('abrir.limpos', { count: deleted.length }) });
        }
        onDone();
      },
      // O erro aparece no diálogo (`fix.error`).
      () => undefined,
    );
  };

  // A tentativa que falhou, com o que já saiu da pasta (o backend ainda acerta o índice; ADR-0081)
  // e sem o que foi desmarcado depois.
  const retry = fix.isError
    ? fix.variables.paths.filter((path) => choices.get(path) !== false)
    : [];
  const failure = fix.isError ? (
    <ErrorPanel
      compact
      error={fix.error}
      {...(retry.length > 0
        ? {
            onRetry: () => {
              clean(retry);
            },
          }
        : {})}
    />
  ) : null;

  return (
    <DialogContent
      size="lg"
      title={
        title !== undefined && items.length > 0
          ? title
          : t('antes.limparTitulo', { ns: 'exportar' })
      }
      footer={
        <>
          <DialogClose asChild>
            <Button variant="ghost" disabled={fix.isPending}>
              {t('acoes.cancelar', { ns: 'comum' })}
            </Button>
          </DialogClose>
          <Button
            variant="primary"
            loading={fix.isPending}
            disabled={selected.size === 0}
            onClick={() => {
              clean([...selected]);
            }}
          >
            {fix.isPending
              ? t('pack.limpando')
              : selected.size === 0
                ? t('abrir.higiene.limpar')
                : t('pack.limpar', { count: selected.size })}
          </Button>
        </>
      }
    >
      {errorPosition === 'above' ? failure : null}
      {items.length > 0 ? (
        <HygieneTable items={items} selected={selected} onSelectedChange={select} />
      ) : null}
      {errorPosition === 'below' ? failure : null}
    </DialogContent>
  );
}
