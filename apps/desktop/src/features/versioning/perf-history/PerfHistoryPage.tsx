/**
 * Desempenho entre versões (SPEC T33; protótipo `desempenho`): a página de detalhe do
 * Histórico, com o gráfico e a tabela equivalente por versão salva, os seletores de medida e de
 * perfil e o que ficou de fora. Os estados: carregando, sem testes comparáveis, perfil sem
 * testes, só uma versão com testes e versão mais pesada.
 */
import { Link } from '@tanstack/react-router';
import { ArrowLeft, Gauge, Lock, Play, TrendingUp } from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { PageHead } from '../../../app/layout/PageHead';
import { EmptyState } from '../../../components/common/EmptyState';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { Segmented } from '../../../components/ui/segmented';
import type {
  Metric,
  PackId,
  PerfHistory,
  TestProfile,
  TestRequest,
} from '../../../lib/ipc/bindings';
import { PERF_REQUEST } from '../../test/perf-report/api';
import { useTestProfiles } from '../../test/profiles/api';
import { profileName, profileSummary } from '../../test/profiles/text';
import { DEFAULT_REQUEST } from '../../test/store';
import { usePerfHistory } from './api';
import { ExcludedTests } from './ExcludedTests';
import { storedProfileName } from './names';
import { latestTested, summaryText, warningText } from './text';
import { useStartTest } from './useStartTest';
import { VersionChart, VersionChartSkeleton, VersionTable } from './VersionChart';
import './perf-history.css';

const METRICS: readonly Metric[] = ['loadTime', 'memory', 'tick'];

export function PerfHistoryPage({ packId }: { packId: PackId }) {
  const { t } = useTranslation('desempenhoVersoes');
  const [chosen, setChosen] = useState<string | null>(null);
  const [wanted, setWanted] = useState<Metric>('loadTime');
  const profiles = useTestProfiles(packId);
  const list = profiles.data?.profiles ?? [];
  // Um perfil escolhido aqui e depois apagado deixa de valer: volta o perfil em uso.
  const kept = list.some((profile) => profile.id === chosen) ? chosen : null;
  const shown = kept ?? profiles.data?.active ?? null;
  // Os números são sempre os do perfil que o seletor mostra.
  const history = usePerfHistory(packId, { profile: shown, enabled: !profiles.isPending });
  const showId = useId();
  const profileId = useId();

  const report = history.data;
  const selected = shown ?? report?.profile ?? '';
  const hasTick =
    report !== undefined &&
    [...report.versions, report.now].some((point) => (point?.tick.tests ?? 0) > 0);
  const metric = wanted === 'tick' && !hasTick ? 'loadTime' : wanted;

  // Na tela sem nada, os seletores só aparecem quando trocar de perfil pode mostrar algo.
  const controls =
    report?.now !== null ||
    latestTested(report) !== undefined ||
    report.excluded.profiles.length > 0;

  let body: ReactNode;
  if (history.isError) {
    body = (
      <ErrorPanel
        error={history.error}
        onRetry={() => {
          void history.refetch();
        }}
      />
    );
  } else if (!report) {
    body = <VersionChartSkeleton />;
  } else {
    body = (
      <Report
        packId={packId}
        report={report}
        metric={metric}
        profiles={list}
        selected={selected}
        active={profiles.data?.active ?? selected}
        onProfile={setChosen}
      />
    );
  }

  return (
    <div className="stack history-page perfv-page">
      <PageHead
        sans
        title={t('titulo')}
        sub={t('sub')}
        back={
          <Button variant="ghost" size="sm" asChild>
            <Link to="/packs/$packId/historico" params={{ packId }}>
              <Icon icon={ArrowLeft} size="sm" />
              {t('historico')}
            </Link>
          </Button>
        }
      />
      {controls && !history.isError ? (
        <div className="perfv-controls" role="group" aria-label={t('opcoes')}>
          <span className="row">
            <span className="t-sm t-2" id={showId}>
              {t('mostrar')}
            </span>
            <Segmented
              labelledBy={showId}
              value={metric}
              onChange={setWanted}
              options={METRICS.filter((value) => value !== 'tick' || hasTick).map((value) => ({
                value,
                label: t(`medida.${value}`),
              }))}
            />
          </span>
          <span className="row">
            <label className="t-sm t-2" htmlFor={profileId}>
              {t('perfil')}
            </label>
            <select
              id={profileId}
              className="select"
              value={selected}
              onChange={(event) => {
                setChosen(event.target.value);
              }}
            >
              {list.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {t('ajustes', {
                    nome: profileName(profile),
                    resumo: profileSummary(profile),
                  })}
                </option>
              ))}
            </select>
          </span>
        </div>
      ) : null}
      {body}
      <p className="perfv-why t-xs t-3">
        <Icon icon={Lock} size="sm" />
        <span>{t('privacidade')}</span>
      </p>
    </div>
  );
}

function Report({
  packId,
  report,
  metric,
  profiles,
  selected,
  active,
  onProfile,
}: {
  packId: PackId;
  report: PerfHistory;
  metric: Metric;
  profiles: readonly TestProfile[];
  selected: string;
  active: string;
  onProfile: (id: string) => void;
}) {
  const { t } = useTranslation('desempenhoVersoes');
  const startTest = useStartTest(packId);
  const latest = latestTested(report);
  const tested = report.versions.filter((point) => point.loadTime.tests > 0);
  const profile = storedProfileName(profiles, selected, report.profileName ?? '');
  // O teste começa com o perfil escolhido aqui, não com o ativo.
  const startWith = (request: TestRequest) => {
    startTest({ ...request, profile: selected });
  };

  if (!latest && !report.now) {
    if (!report.profileTested && report.excluded.profiles.length > 0) {
      return (
        <EmptyState
          compact
          glyph="search"
          title={t('semPerfil', { perfil: profile })}
          text={t('semPerfilTexto', { perfil: profile })}
          actions={
            selected === active ? undefined : (
              <Button
                icon={ArrowLeft}
                onClick={() => {
                  onProfile(active);
                }}
              >
                {t('voltar', { perfil: storedProfileName(profiles, active, '') })}
              </Button>
            )
          }
        />
      );
    }
    const hasExcluded = Object.values(report.excluded).some((value) =>
      Array.isArray(value) ? value.length > 0 : value > 0,
    );
    return (
      <>
        <EmptyState
          glyph="clock"
          title={t('vazio')}
          text={t('vazioTexto')}
          actions={
            <Button
              variant="primary"
              icon={Play}
              onClick={() => {
                startWith(DEFAULT_REQUEST);
              }}
            >
              {t('testar')}
            </Button>
          }
        />
        {hasExcluded ? <ExcludedTests excluded={report.excluded} profiles={profiles} /> : null}
      </>
    );
  }

  const test = (
    <Button
      size="sm"
      icon={Play}
      onClick={() => {
        startWith(DEFAULT_REQUEST);
      }}
    >
      {t('testar')}
    </Button>
  );
  // Só uma versão com testes (e nenhuma antes dela fora das barras).
  const onlyOne = tested.length === 1 && latest !== undefined && !latest.comparison;
  const nowTests = report.now?.loadTime.tests ?? 0;
  const warning = latest ? warningText(latest, profile) : null;

  let notice: ReactNode = null;
  if (onlyOne) {
    notice = (
      <Alert kind="info" title={t('uma')} actions={test}>
        {t('umaTexto', { versao: latest.version ?? '' })}
        {nowTests === 1 ? ` ${t('umaAgora')}` : null}
      </Alert>
    );
  } else if (latest && warning) {
    notice = (
      <Alert
        kind="warn"
        icon={TrendingUp}
        title={t('tituloPesada', { versao: latest.version ?? '' })}
        actions={
          <Button
            size="sm"
            icon={Gauge}
            onClick={() => {
              startWith(PERF_REQUEST);
            }}
          >
            {t('testarPerfil')}
          </Button>
        }
      >
        {warning}
      </Alert>
    );
  } else if (latest?.comparison?.few) {
    notice = <Alert kind="info" title={t('poucos')} actions={test} />;
  }

  return (
    <>
      {notice}
      {report.now && !(onlyOne && nowTests === 1) ? (
        <Alert kind="neutral" title={summaryText(report.now)}>
          {t('agoraTexto')}
        </Alert>
      ) : null}
      {report.versions.length > 0 ? (
        <>
          <VersionChart points={report.versions} metric={metric} />
          <VersionTable points={report.versions} metric={metric} />
        </>
      ) : null}
      <ExcludedTests excluded={report.excluded} profiles={profiles} />
    </>
  );
}
