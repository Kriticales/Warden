/**
 * Aviso passageiro do cabeçalho: arquivos que não devem ir para os jogadores (higiene do T04),
 * que o "Agora não" de Abrir pack deixou para depois. Abre o diálogo de limpar, o mesmo que a
 * seção Exportar abre em "Antes de exportar".
 */
import { TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../../components/ui/icon';
import { useHygieneScan } from '../../packs/api';
import { HygieneCleanupDialog } from '../../packs/components/HygieneCleanupDialog';
import type { HeaderSlotProps } from '../header/slots';

export function HygieneAlert({ packId, pack }: HeaderSlotProps) {
  const { t } = useTranslation('editor');
  const [open, setOpen] = useState(false);
  const scan = useHygieneScan(packId, pack.readOnlyReason === null);
  const items = scan.data ?? [];
  const title = t('cabecalho.higiene', { count: items.length });
  return (
    <>
      {scan.isSuccess && items.length > 0 ? (
        <button
          type="button"
          className="headalert headalert--warn"
          onClick={() => {
            setOpen(true);
          }}
        >
          <Icon icon={TriangleAlert} size="sm" />
          {title}
        </button>
      ) : null}
      <HygieneCleanupDialog
        packId={packId}
        items={items}
        open={open}
        title={title}
        // Acima da tabela, para a falha não ficar abaixo da rolagem.
        errorPosition="above"
        onClose={() => {
          setOpen(false);
        }}
      />
    </>
  );
}
