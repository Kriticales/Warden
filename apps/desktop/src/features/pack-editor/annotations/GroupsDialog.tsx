/**
 * Diálogo "Grupos do pack" (protótipo `grupos`): os grupos com a quantidade de mods e "Novo
 * grupo". Renomear e Apagar ainda não têm tela aprovada (o protótipo mostra só os botões); os
 * comandos existem (`groups_rename`, `groups_delete`).
 */
import { Plus } from 'lucide-react';
import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogClose, DialogContent } from '../../../components/ui/dialog';
import type { Annotations, PackId } from '../../../lib/ipc/bindings';
import { useCreateGroup } from './api';
import { MAX_GROUP_NAME, membersByGroup, newGroupName } from './model';
import './annotations.css';

export interface GroupsDialogProps {
  packId: PackId;
  annotations: Annotations;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function GroupsDialog({ packId, annotations, open, onOpenChange }: GroupsDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? <GroupsContent packId={packId} annotations={annotations} /> : null}
    </Dialog>
  );
}

function GroupsContent({ packId, annotations }: { packId: PackId; annotations: Annotations }) {
  const { t } = useTranslation('notasEGrupos');
  const inputId = useId();
  const [name, setName] = useState('');
  const create = useCreateGroup(packId);
  const members = membersByGroup(annotations);
  const valid = newGroupName(name, annotations.groups);

  return (
    <DialogContent
      title={t('dialogo.titulo')}
      description={t('dialogo.descricao')}
      footer={
        <DialogClose asChild>
          <Button variant="ghost">{t('dialogo.fechar')}</Button>
        </DialogClose>
      }
    >
      {annotations.groups.length === 0 ? (
        <p className="t-sm t-2">
          <b>{t('dialogo.vazioTitulo')}</b> {t('dialogo.vazio')}
        </p>
      ) : (
        <ul className="annot-groups">
          {annotations.groups.map((group) => (
            <li key={group.id} className="annot-groups__row">
              <span className="gchip">
                <span className="gchip__mark" aria-hidden="true" />
                <span>{group.name}</span>
              </span>
              <span className="t-sm t-3">
                {t('seletor.mods', { count: members.get(group.id) ?? 0 })}
              </span>
            </li>
          ))}
        </ul>
      )}
      <form
        className="field annot-groups__new"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          if (valid === null || create.isPending) return;
          create.mutate(valid, {
            onSuccess: () => {
              setName('');
            },
          });
        }}
      >
        <label className="field__label" htmlFor={inputId}>
          {t('dialogo.campo')}
        </label>
        <div className="row">
          <input
            id={inputId}
            className="input"
            value={name}
            placeholder={t('dialogo.exemplo')}
            maxLength={MAX_GROUP_NAME}
            aria-describedby={`${inputId}-dica`}
            onChange={(event) => {
              setName(event.target.value);
            }}
          />
          <Button type="submit" icon={Plus} loading={create.isPending} disabled={valid === null}>
            {t('dialogo.criar')}
          </Button>
        </div>
        <div className="field__hint" id={`${inputId}-dica`}>
          {t('dialogo.dica')}
        </div>
      </form>
      {create.isError ? <ErrorPanel compact error={create.error} /> : null}
    </DialogContent>
  );
}
