/**
 * O gráfico por versão salva e a tabela equivalente (SPEC T33; design system `versionChart` e
 * `versionTable`): barras de blocos a partir do zero, uma por versão. O gráfico é decorativo
 * para o leitor de tela; quem é lido é a tabela. A versão mais pesada leva o selo com ícone e
 * palavra, o contorno e a linha marcada na tabela.
 */
import { TrendingUp } from 'lucide-react';
import type { CSSProperties } from 'react';
import { useTranslation } from 'react-i18next';

import { Skeleton } from '../../../components/common/LoadingState';
import { Icon } from '../../../components/ui/icon';
import { cn } from '../../../lib/cn';
import { formatDate } from '../../../lib/format';
import type { HistoryPoint, Metric } from '../../../lib/ipc/bindings';
import { differenceText, measureOf, valueText } from './text';

/** Blocos de uma barra cheia. */
const ROWS = 10;
/** Folga acima da maior mediana, para a barra mais alta não encostar no topo. */
const HEADROOM = 1.1;
/** Alturas do esqueleto (as do protótipo). */
const LOADING = [6, 7, 6, 8, 7];

function plotStyle(columns: number): CSSProperties {
  return { '--cols': columns, '--vrows': ROWS } as CSSProperties;
}

export function VersionChartSkeleton() {
  const { t } = useTranslation('desempenhoVersoes');
  return (
    <figure className="vchart" aria-busy="true">
      <div className="vchart__plot" style={plotStyle(LOADING.length)} aria-hidden="true">
        {LOADING.map((height, index) => (
          <div className="vcol" key={index}>
            <span className="vcol__up">
              <span className="vcol__val">
                <Skeleton width="56px" />
              </span>
              <span className="vcol__bar">
                {Array.from({ length: height }, (_, block) => (
                  <i className="sk" key={block} />
                ))}
              </span>
            </span>
            <span className="vcol__ver">
              <Skeleton width="40px" />
            </span>
          </div>
        ))}
      </div>
      <figcaption className="vchart__cap" role="status">
        {t('carregando')}
      </figcaption>
    </figure>
  );
}

interface Props {
  /** As versões, da mais antiga à mais nova. */
  points: readonly HistoryPoint[];
  metric: Metric;
}

export function VersionChart({ points, metric }: Props) {
  const { t } = useTranslation('desempenhoVersoes');
  const max = Math.max(...points.map((point) => measureOf(point, metric).median ?? 0)) * HEADROOM;
  return (
    <figure className="vchart">
      <div className="vchart__plot" style={plotStyle(points.length)} aria-hidden="true">
        {points.map((point) => {
          const measure = measureOf(point, metric);
          const { median, tests } = measure;
          const hot = point.comparison?.heavier === metric;
          const version = point.version ?? '';
          const count = t('quantidade', { count: tests });
          const values = { versao: version, valor: valueText(metric, median), testes: count };
          const tip =
            median === null
              ? t('dicaSem', { versao: version })
              : measure.previous === null
                ? t('dica', values)
                : t('dicaDiferenca', { ...values, diferenca: differenceText(metric, measure) });
          return (
            <div
              key={version}
              className={cn('vcol', hot && 'is-hot', median === null && 'is-empty')}
              title={tip}
            >
              <span className="vcol__up">
                {hot ? (
                  <span className="vcol__flag">
                    <Icon icon={TrendingUp} size="sm" />
                    {t('pesada')}
                  </span>
                ) : null}
                {median === null ? null : (
                  <span className="vcol__val">{valueText(metric, median)}</span>
                )}
                <span className="vcol__bar">
                  {median === null ? (
                    <span className="vcol__none">{t('semTestes')}</span>
                  ) : (
                    Array.from(
                      { length: Math.max(1, Math.round((median / (max || 1)) * ROWS)) },
                      (_, block) => <i key={block} />,
                    )
                  )}
                </span>
              </span>
              <span className="vcol__ver">{version}</span>
              <span className="vcol__n">{count}</span>
            </div>
          );
        })}
      </div>
      <figcaption className="vchart__cap">
        {metric === 'tick' ? t('legendaTick') : t('legenda')}
      </figcaption>
    </figure>
  );
}

export function VersionTable({ points, metric }: Props) {
  const { t } = useTranslation('desempenhoVersoes');
  return (
    <div className="tablewrap vtable">
      <table className="table">
        <caption>{t('tabela', { medida: t(`medida.${metric}`) })}</caption>
        <thead>
          <tr>
            <th scope="col">{t('versao')}</th>
            <th scope="col">{t('salva')}</th>
            <th scope="col" className="num">
              {t('mediana')}
            </th>
            <th scope="col" className="num">
              {t('testes')}
            </th>
            <th scope="col" className="num">
              {t('diferenca')}
            </th>
          </tr>
        </thead>
        <tbody>
          {points.map((point) => {
            const measure = measureOf(point, metric);
            const hot = point.comparison?.heavier === metric;
            const saved = point.date === null ? NaN : Date.parse(point.date);
            const difference = differenceText(metric, measure);
            const slower = (measure.median ?? 0) > (measure.previous ?? Infinity);
            const quiet = measure.median === null || measure.previous === null;
            return (
              <tr key={point.version} className={hot ? 'is-hot' : undefined}>
                <td className="t-mono">{point.version}</td>
                <td className="t-2">{Number.isNaN(saved) ? '' : formatDate(saved)}</td>
                <td className="num">{valueText(metric, measure.median)}</td>
                <td className="num">{measure.tests}</td>
                <td className="num">
                  {hot ? (
                    <span className="vtable__hot">
                      <Icon icon={TrendingUp} size="sm" />
                      {difference} · {t('marca')}
                    </span>
                  ) : (
                    <span className={quiet ? 't-3' : slower ? 't-2' : 't-ok'}>{difference}</span>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
