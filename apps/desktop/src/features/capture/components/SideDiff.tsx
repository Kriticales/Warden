/**
 * O que mudou num lado do conflito (pack ou jogo) desde o início do teste. Sem os dois textos não
 * há diferença para mostrar: diz por quê, em vez de mostrar o arquivo inteiro como acrescentado.
 */
import { useTranslation } from 'react-i18next';

import { DiffView } from '../../../components/common/DiffView';

export interface SideDiffProps {
  title: string;
  /** O texto no início do teste (`null`: não existia ou não foi guardado). */
  base: string | null;
  baseExisted: boolean;
  /** O texto agora (`null`: não existe ou não é texto). */
  now: string | null;
  exists: boolean;
}

export function SideDiff({ title, base, baseExisted, now, exists }: SideDiffProps) {
  const { t } = useTranslation('captura');
  const notText = exists && now === null;
  if (!notText && (base !== null || !baseExisted)) {
    return <DiffView file={title} before={base ?? ''} after={now ?? ''} />;
  }
  return (
    <div className="stack-2">
      <p className="t-sm t-strong">{title}</p>
      <p className="t-sm t-2">{notText ? t('diferenca.semTexto') : t('diferenca.semInicio')}</p>
    </div>
  );
}
