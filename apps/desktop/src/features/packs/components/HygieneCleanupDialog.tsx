/**
 * Diálogo "Limpar N arquivos" da higiene de um pack aberto, o mesmo no aviso do cabeçalho e em
 * Exportar: a tabela com tudo marcado e a limpeza, com ponto de segurança antes (ADR-0081).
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
  // O que a pessoa desmarcou, e não o que está marcado: a lista é relida com o diálogo aberto,
  // e o que ela quis manter não pode voltar marcado. Um item novo entra marcado (SPEC T04).
  const [kept, setKept] = useState<ReadonlySet<string>>(() => new Set());
  const selected = new Set(items.map((item) => item.path).filter((path) => !kept.has(path)));

  const select = (next: ReadonlySet<string>) => {
    const unchecked = new Set(kept);
    for (const { path } of items) {
      if (next.has(path)) unchecked.delete(path);
      else unchecked.add(path);
    }
    setKept(unchecked);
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
  const retry = fix.isError ? fix.variables.paths.filter((path) => !kept.has(path)) : [];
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
            {fix.isPending ? t('pack.limpando') : t('pack.limpar', { count: selected.size })}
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
