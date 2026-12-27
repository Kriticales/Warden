/**
 * "N testes ficaram de fora · Ver por quê" (SPEC T33; CA-T33-02): cada teste conta uma vez,
 * no motivo dele.
 */
import { useTranslation } from 'react-i18next';

import type { HistoryExclusions, TestProfile } from '../../../lib/ipc/bindings';
import { storedProfileName } from './names';

interface Reason {
  key: string;
  count: number;
  text: string;
  hint?: string;
}

export function ExcludedTests({
  excluded,
  profiles,
}: {
  excluded: HistoryExclusions;
  /** Os perfis de agora, para o nome atual (um perfil apagado fica com o nome gravado). */
  profiles: readonly TestProfile[];
}) {
  const { t } = useTranslation('desempenhoVersoes');
  const nameOf = (id: string, stored: string) => storedProfileName(profiles, id, stored);

  const reasons: Reason[] = [
    ...excluded.profiles.map(({ id, name, tests }) => {
      const nome = nameOf(id, name);
      return {
        key: `perfil-${id}-${name}`,
        count: tests,
        text: nome ? t('fora.perfil', { count: tests, nome }) : t('fora.semNome', { count: tests }),
        hint: t('fora.perfilDica'),
      };
    }),
    {
      key: 'computador',
      count: excluded.machine,
      text: t('fora.computador', { count: excluded.machine }),
    },
    {
      key: 'primeira',
      count: excluded.firstLaunch,
      text: t('fora.primeira', { count: excluded.firstLaunch }),
      hint: t('fora.primeiraDica'),
    },
    {
      key: 'travou',
      count: excluded.crashed,
      text: t('fora.travou', { count: excluded.crashed }),
    },
    {
      key: 'fechou',
      count: excluded.notLoaded,
      text: t('fora.fechou', { count: excluded.notLoaded }),
    },
    {
      key: 'desempenho',
      count: excluded.performance,
      text: t('fora.desempenho', { count: excluded.performance }),
      hint: t('fora.desempenhoDica'),
    },
    { key: 'modo', count: excluded.otherMode, text: t('fora.modo', { count: excluded.otherMode }) },
    {
      key: 'naoSalvo',
      count: excluded.unsaved,
      text: t('fora.naoSalvo', { count: excluded.unsaved }),
    },
  ].filter((reason) => reason.count > 0);
  const total = reasons.reduce((sum, reason) => sum + reason.count, 0);

  if (total === 0) {
    return <p className="t-sm t-3">{t('fora.nenhum')}</p>;
  }
  return (
    <details className="disclosure">
      <summary>{t('fora.total', { count: total })}</summary>
      <ul className="stack-2 t-sm perfv-reasons">
        {reasons.map((reason) => (
          <li key={reason.key}>
            <b>{t('quantidade', { count: reason.count })}</b> {reason.text}
            {reason.hint ? <span className="t-3"> · {reason.hint}</span> : null}
          </li>
        ))}
      </ul>
    </details>
  );
}
