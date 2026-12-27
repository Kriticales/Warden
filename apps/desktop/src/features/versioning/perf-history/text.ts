/**
 * Números e frases de Desempenho entre versões (SPEC T33). O veredito e o percentual vêm do
 * Rust; aqui só se escrevem os valores. Funções puras sobre o i18n.
 */
import i18n from '../../../i18n';
import type {
  HistoryMeasure,
  HistoryPoint,
  Metric,
  PerfHistory,
  VersionComparison,
} from '../../../lib/ipc/bindings';
import { heavierText, tickText } from '../../diagnostics/perf/text';
import { loadTimeText, memoryText } from '../../test/perf-strip/format';
import { formatDuration } from '../../test/text';

const t = i18n.getFixedT(null, 'desempenhoVersoes');

export function valueText(metric: Metric, value: number | null): string {
  if (value === null) return '—';
  switch (metric) {
    case 'loadTime':
      return loadTimeText(value);
    case 'memory':
      return memoryText(value);
    case 'tick':
      return tickText(value);
  }
}

/** A medida de um ponto. */
export function measureOf(point: HistoryPoint, metric: Metric): HistoryMeasure {
  return metric === 'loadTime' ? point.loadTime : metric === 'memory' ? point.memory : point.tick;
}

function sign(value: number): string {
  return value > 0 ? '+' : value < 0 ? '−' : '±';
}

/** Arredonda para o lado do zero, como o aviso: nunca exagera a diferença. */
function percentOf(current: number, previous: number): number | null {
  return previous > 0 ? Math.trunc((100 * (current - previous)) / previous) : null;
}

/** "+7 s (+8%)"; "primeira com testes"; "sem testes comparáveis". */
export function differenceText(metric: Metric, { median, previous }: HistoryMeasure): string {
  if (median === null) return t('semTestes');
  if (previous === null) return t('primeira');
  const delta = median - previous;
  // Uma diferença de tempo de menos de 1 s é "0 s", não "menos de 1 s".
  const size = Math.abs(delta);
  const amount = `${sign(delta)}${metric === 'loadTime' ? formatDuration(size) : valueText(metric, size)}`;
  const percent = percentOf(median, previous);
  if (percent === null) return amount;
  return `${amount} (${sign(percent)}${String(Math.abs(percent))}%)`;
}

/** A versão salva mais nova com testes comparáveis. */
export function latestTested(report: PerfHistory): HistoryPoint | undefined {
  return report.versions.findLast((point) => point.loadTime.tests > 0);
}

/** A comparação do aviso no formato do bloco da seção Problemas, que já tem as frases. */
function asVersionComparison(point: HistoryPoint): VersionComparison | null {
  const comparison = point.comparison;
  if (!comparison?.heavier || point.version === null) return null;
  const { median, previous } = measureOf(point, comparison.heavier);
  if (median === null || previous === null) return null;
  return {
    status: 'heavier',
    version: point.version,
    previousVersion: comparison.version,
    metric: comparison.heavier,
    current: median,
    previous,
    percent: comparison.percent,
  };
}

/**
 * O texto do aviso de versão mais pesada, com os números (`null` sem veredito). O de tempo para
 * abrir diz quantos testes comparou quando as duas versões têm a mesma quantidade.
 */
export function warningText(point: HistoryPoint, profile: string): string | null {
  const comparison = asVersionComparison(point);
  if (!comparison) return null;
  if (comparison.metric !== 'loadTime' || comparison.current === null) {
    return heavierText(comparison);
  }
  const values = {
    tempo: valueText('loadTime', comparison.current),
    percentual: comparison.percent ?? 0,
    anterior: comparison.previousVersion,
    antes: valueText('loadTime', comparison.previous),
  };
  const tests = point.loadTime.tests;
  return tests === point.comparison?.tests
    ? t('avisoMesmoNumero', { ...values, count: tests, perfil: profile })
    : t('aviso', values);
}

/** A linha do bloco do Histórico: "1.5.0 abre em 2 min 6 s, 21% mais lenta que a 1.4.2". */
export function summaryText(point: HistoryPoint): string {
  const versao = point.version ?? t('agora');
  const tempo = valueText('loadTime', point.loadTime.median);
  const comparison = asVersionComparison(point);
  if (!comparison) return t('resumo', { versao, tempo });
  if (comparison.metric !== 'loadTime') {
    return heavierText(comparison) ?? t('resumo', { versao, tempo });
  }
  return t('lenta', {
    versao,
    tempo,
    percentual: comparison.percent ?? 0,
    anterior: comparison.previousVersion,
  });
}
