/**
 * O que se ignora pelo cartão Saúde do pack (SPEC T14 item 1; ADR-0091), num lugar só.
 *
 * Ignorável: aviso permanente sobre o pack, que não some ao testar de novo (achado de gravidade
 * aviso ou informação, e "sem versão nova"). Erro só se ignora na linha dele em "Achados antes do
 * teste", porque isso destrava o teste; o que vem dos testes não se ignora: testa-se de novo.
 */
import type { TFunction } from 'i18next';

import type { HealthLine, HealthReason, HealthScore } from '../../../lib/ipc/bindings';

/** O id que o motivo tem na lista de ignorados do pack (`null`: o motivo não tem como entrar nela). */
export function ignoreIdOf(reason: HealthReason): string | null {
  switch (reason.kind) {
    case 'finding':
      return reason.findingId;
    case 'noNewVersion':
      return reason.ignoreId;
    case 'lastTest':
    case 'crash':
    case 'slowLoad':
    case 'lowMemory':
      return null;
  }
}

/** Se o cartão oferece **Ignorar** para o motivo. (Voltar a contar vale para qualquer ignorado.) */
export function canIgnore(reason: HealthReason): boolean {
  return ignoreIdOf(reason) !== null && !(reason.kind === 'finding' && reason.severity === 'error');
}

function counted(health: HealthScore, category: HealthLine['category']): HealthLine | undefined {
  return health.lines.find((line) => line.category === category && !line.ignored);
}

/**
 * O que aconteceu com a nota, para o aviso rápido: as duas notas são as que o Warden calculou,
 * nunca uma conta daqui. Sem uma delas (`null`), não há o que dizer.
 */
export function noteChange(
  before: HealthScore | null,
  after: HealthScore | null,
  category: HealthLine['category'],
  t: TFunction<'saude'>,
): string | null {
  if (before === null || after === null) return null;
  if (before.score !== after.score) {
    return t('ignorar.foi', { antes: before.score, depois: after.score });
  }
  const lines = [counted(before, category), counted(after, category)];
  const stuck =
    lines[0]?.points === lines[1]?.points &&
    lines.some((line) => line !== undefined && line.rawPoints > line.points);
  return stuck
    ? t('ignorar.continuaNoLimite', { nota: after.score, categoria: t(`categoria.${category}`) })
    : t('ignorar.continua', { nota: after.score });
}
