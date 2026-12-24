/**
 * Aviso passageiro do cabeçalho: arquivos que não devem ir para os jogadores (higiene do T04),
 * que o "Agora não" de Abrir pack deixou para depois. Abre um diálogo com a mesma tabela e o
 * "Limpar N arquivos" (com ponto de segurança antes). Fica aqui até a seção Exportar existir
 * (E-01), que passa a mostrar a verificação antes de exportar.
 */
import { TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogClose, DialogContent } from '../../../components/ui/dialog';
import { Icon } from '../../../components/ui/icon';
import { showToast } from '../../../components/ui/toast';
import type { HygieneFinding, PackId } from '../../../lib/ipc/bindings';
import { useHygieneFix, useHygieneScan } from '../../packs/api';
import { HygieneTable } from '../../packs/components/HygieneTable';
import type { HeaderSlotProps } from '../header/slots';

export function HygieneAlert({ packId, pack }: HeaderSlotProps) {
  const { t } = useTranslation('editor');
  const [open, setOpen] = useState(false);
  const scan = useHygieneScan(packId, pack.readOnlyReason === null);
  // A mutation fica aqui, fora do diálogo: o resultado chega mesmo que a releitura mude a lista.
  const fix = useHygieneFix();
  const items = scan.data ?? [];
  // Sem itens não há o que limpar, mas uma limpeza em andamento ou que falhou continua na tela.
  const showDialog = open && (items.length > 0 || fix.isPending || fix.isError);
  if (open && !showDialog) {
    // Fecha de vez: um item que apareça depois não pode reabrir o diálogo sozinho.
    setOpen(false);
  }
  return (
    <>
      {scan.isSuccess && items.length > 0 ? (
        <button
          type="button"
          className="headalert headalert--warn"
          onClick={() => {
            fix.reset();
            setOpen(true);
          }}
        >
          <Icon icon={TriangleAlert} size="sm" />
          {t('cabecalho.higiene', { count: items.length })}
        </button>
      ) : null}
      <Dialog
        open={showDialog}
        onOpenChange={(next) => {
          // Enquanto limpa, não fecha: uma falha precisa aparecer.
          if (!fix.isPending) setOpen(next);
        }}
      >
        {showDialog ? (
          <HygieneCleanup
            packId={packId}
            items={items}
            fix={fix}
            onDone={() => {
              setOpen(false);
            }}
          />
        ) : null}
      </Dialog>
    </>
  );
}

function HygieneCleanup({
  packId,
  items,
  fix,
  onDone,
}: {
  packId: PackId;
  items: readonly HygieneFinding[];
  fix: ReturnType<typeof useHygieneFix>;
  onDone: () => void;
}) {
  const { t } = useTranslation(['editor', 'packs', 'exportar']);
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
        // Vazio: o que foi pedido já tinha saído da pasta (nova tentativa depois de uma falha).
        if (deleted.length > 0) {
          showToast({
            kind: 'ok',
            title: t('abrir.limpos', { ns: 'packs', count: deleted.length }),
          });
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

  return (
    <DialogContent
      size="lg"
      title={
        items.length > 0
          ? t('cabecalho.higiene', { count: items.length })
          : t('antes.limparTitulo', { ns: 'exportar' })
      }
      footer={
        <>
          <DialogClose asChild>
            <Button variant="ghost" disabled={fix.isPending}>
              {t('ajustesTeste.cancelar')}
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
              ? t('pack.limpando', { ns: 'packs' })
              : t('pack.limpar', { ns: 'packs', count: selected.size })}
          </Button>
        </>
      }
    >
      {/* Acima da tabela, para a falha não ficar abaixo da rolagem. */}
      {fix.isError ? (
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
      ) : null}
      {items.length > 0 ? (
        <HygieneTable items={items} selected={selected} onSelectedChange={select} />
      ) : null}
    </DialogContent>
  );
}
