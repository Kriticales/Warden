/**
 * O bloco "Desempenho entre versões" do Histórico (SPEC T17 e T33; protótipo `historico`): uma
 * linha sobre a versão salva mais nova com testes comparáveis e o link para a página. Sem teste
 * comparável, o bloco não aparece (não há desenho para esse caso).
 */
import { Link } from '@tanstack/react-router';
import { ChartColumn, TriangleAlert } from 'lucide-react';
import { useId } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import type { PackId } from '../../../lib/ipc/bindings';
import { usePerfHistory } from './api';
import { latestTested, summaryText } from './text';
import './perf-history.css';

export function HistoryPerfBlock({ packId }: { packId: PackId }) {
  const { t } = useTranslation('desempenhoVersoes');
  const titleId = useId();
  const history = usePerfHistory(packId);
  // Um erro aparece na página, que tem onde tentar de novo.
  const point = history.data ? latestTested(history.data) : undefined;
  if (!point) return null;
  const line = summaryText(point);
  return (
    <section className="panel row row--between row--wrap" aria-labelledby={titleId}>
      <div>
        <h2 className="panel__title panel__title--sans" id={titleId}>
          {t('titulo')}
        </h2>
        <p className="t-sm t-2 perfv-line">
          {point.comparison?.heavier ? (
            <span className="status status--warn">
              <Icon icon={TriangleAlert} />
              {line}
            </span>
          ) : (
            line
          )}
        </p>
      </div>
      <Button size="sm" asChild>
        <Link to="/packs/$packId/historico/desempenho" params={{ packId }}>
          <Icon icon={ChartColumn} size="sm" />
          {t('ver')}
        </Link>
      </Button>
    </section>
  );
}
