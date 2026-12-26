/**
 * "O que tirou pontos" e "Ignorados por você" (SPEC T14 item 1; ADR-0091): a lista com o botão
 * **Ignorar** em cada motivo ignorável e, embaixo, o grupo recolhido do que foi ignorado, com
 * **Voltar a contar**. Um clique por vez: os outros botões esperam o que está rodando.
 */
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';

import { showToast } from '../../../components/ui/toast';
import type { HealthLine } from '../../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../../lib/ipc/errors';
import { useIgnoreReason } from './api';
import {
  HealthLosses,
  IgnoredLosses,
  type IgnoreActions,
  type IgnoreTarget,
  type LossesContext,
} from './HealthLosses';
import { ignoreIdOf, noteChange } from './ignore';

/** O botão clicado: quando ele sair da lista, o foco vai para o que ficou no lugar. */
interface FocusGoal {
  button: 'ignorar' | 'voltar';
  id: string;
  index: number;
}

function buttonsOf(box: HTMLElement, button: FocusGoal['button']): HTMLElement[] {
  return Array.from(box.querySelectorAll<HTMLElement>(`button[data-${button}]`));
}

export function HealthReasons({ lines, context }: { lines: HealthLine[]; context: LossesContext }) {
  const { t } = useTranslation('saude');
  const ignore = useIgnoreReason(context.packId);
  const boxRef = useRef<HTMLDivElement>(null);
  const focusGoal = useRef<FocusGoal | null>(null);

  const counted = lines.filter((line) => !line.ignored);
  const ignored = lines
    .filter((line) => line.ignored)
    .flatMap((line) => line.reasons.map((reason) => ({ reason, category: line.category })));

  useEffect(() => {
    const goal = focusGoal.current;
    const box = boxRef.current;
    if (goal === null || box === null) return;
    const left = buttonsOf(box, goal.button);
    // A nota nova ainda não chegou: o botão clicado continua na lista.
    if (left.some((button) => button.dataset[goal.button] === goal.id)) return;
    focusGoal.current = null;
    // O foco só ficou sem dono se estava no botão que saiu.
    if (document.activeElement !== null && document.activeElement !== document.body) return;
    const next =
      left[Math.min(goal.index, left.length - 1)] ??
      (goal.button === 'ignorar'
        ? box.querySelector<HTMLElement>('summary')
        : buttonsOf(box, 'ignorar')[0]) ??
      box.querySelector<HTMLElement>('h3');
    next?.focus();
  }, [lines]);

  async function change(target: IgnoreTarget, value: boolean): Promise<void> {
    try {
      const { before, after } = await ignore.mutateAsync({ id: target.id, ignored: value });
      const text = noteChange(before, after, target.category, t);
      showToast({
        kind: 'ok',
        title: value ? t('ignorar.ignorado') : t('ignorar.voltou'),
        ...(text === null ? {} : { text }),
        ...(value
          ? {
              action: {
                label: t('ignorar.desfazer'),
                altText: t('ignorar.desfazerOnde'),
                onClick: () => {
                  void change(target, false);
                },
              },
            }
          : {}),
      });
    } catch (error) {
      focusGoal.current = null;
      showToast({ kind: 'danger', title: appErrorMessage(toAppError(error)) });
    }
  }

  const actions: IgnoreActions = {
    busyId: ignore.isPending ? ignore.variables.id : null,
    onChange: (target, value) => {
      if (ignore.isPending) return;
      const button = value ? 'ignorar' : 'voltar';
      const buttons = boxRef.current === null ? [] : buttonsOf(boxRef.current, button);
      const index = buttons.findIndex((element) => element.dataset[button] === target.id);
      focusGoal.current = { button, id: target.id, index: Math.max(index, 0) };
      void change(target, value);
    },
  };

  return (
    <div className="health-panel__losses" ref={boxRef}>
      <h3 className="panel__subtitle" tabIndex={-1}>
        {t('tirouPontos')}
      </h3>
      {counted.length > 0 ? (
        <HealthLosses lines={counted} context={context} actions={actions} />
      ) : (
        <p className="t-sm t-3">{t('nadaTirou')}</p>
      )}
      {ignored.length > 0 ? (
        <details className="disclosure">
          <summary>{t('ignorados', { count: ignored.length })}</summary>
          <IgnoredLosses
            items={ignored.map((item) => ({ ...item, id: ignoreIdOf(item.reason) }))}
            context={context}
            actions={actions}
          />
        </details>
      ) : null}
    </div>
  );
}
