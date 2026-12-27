/**
 * A caixa das notas dos mods, no Salvar versão e no Publicar (SPEC T31, T16 e T18; protótipo
 * `salvar` e `publicar`).
 */
import { useTranslation } from 'react-i18next';

import { Checkbox } from '../../settings/components/fields';

export interface NotesOptionProps {
  place: 'save' | 'publish';
  checked: boolean;
  onChange: (checked: boolean) => void;
}

export function NotesOption({ place, checked, onChange }: NotesOptionProps) {
  const { t } = useTranslation('notasEGrupos');
  return (
    <Checkbox
      label={<b>{t(place === 'save' ? 'resumo.salvar' : 'resumo.publicar')}</b>}
      desc={t('resumo.descricao')}
      checked={checked}
      onChange={onChange}
    />
  );
}
