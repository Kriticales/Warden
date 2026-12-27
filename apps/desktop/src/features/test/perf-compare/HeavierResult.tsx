/**
 * "Esta versão está mais pesada" no resultado do teste (SPEC T33; protótipo
 * `teste-fechou~pesada`): só num teste normal que carregou e que entrou na comparação de uma
 * versão salva que passou do critério. Testes de alterações não salvas não recebem o aviso.
 */
import { Link } from '@tanstack/react-router';
import { ChartColumn, Gauge, TrendingUp } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { usePerfHistory } from '../../versioning/perf-history/api';
import { storedProfileName } from '../../versioning/perf-history/names';
import { warningText } from '../../versioning/perf-history/text';
import { useStartTest } from '../../versioning/perf-history/useStartTest';
import { PERF_REQUEST } from '../perf-report/api';
import { useTestProfiles } from '../profiles/api';
import type { ResultBlockProps } from '../result-blocks';

export function HeavierResult({ packId, session }: ResultBlockProps) {
  const { t } = useTranslation('desempenhoVersoes');
  const comparable = session.mode === 'normal' && (session.perf?.loadedMs ?? null) !== null;
  const history = usePerfHistory(packId, { session: session.id, enabled: comparable });
  const profiles = useTestProfiles(packId, comparable);
  const startTest = useStartTest(packId);

  const report = history.data;
  const point = report?.versions.find((version) => version.selected);
  if (!report || !point) return null;
  const profile = storedProfileName(
    profiles.data?.profiles ?? [],
    report.profile,
    report.profileName ?? '',
  );
  const text = warningText(point, profile);
  if (!text) return null;

  return (
    <Alert
      kind="warn"
      icon={TrendingUp}
      title={t('resultado')}
      actions={
        <>
          <Button size="sm" asChild>
            <Link to="/packs/$packId/historico/desempenho" params={{ packId }}>
              <Icon icon={ChartColumn} size="sm" />
              {t('ver')}
            </Link>
          </Button>
          <Button
            size="sm"
            variant="ghost"
            icon={Gauge}
            onClick={() => {
              // O perfil daquele teste, mesmo que o ativo já seja outro.
              startTest({ ...PERF_REQUEST, profile: report.profile });
            }}
          >
            {t('testarPerfil')}
          </Button>
        </>
      }
    >
      {text}
    </Alert>
  );
}
