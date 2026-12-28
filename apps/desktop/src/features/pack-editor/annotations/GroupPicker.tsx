/**
 * "Pôr no grupo ▾" (protótipo `groupPicker`): marca e desmarca grupos para os itens escolhidos,
 * com "Novo grupo…". É um menu: abre com Enter, as setas passam pelos grupos, Esc fecha. O menu
 * continua aberto depois de marcar, para marcar mais de um.
 */
import * as MenuPrimitive from '@radix-ui/react-dropdown-menu';
import { ChevronDown, Plus, Tag } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { Button, buttonVariants } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { showToast } from '../../../components/ui/toast';
import type { Annotations, PackId } from '../../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../../lib/ipc/errors';
import { useSetGroups } from './api';
import { groupsByPath, membersByGroup } from './model';
import './annotations.css';

export interface GroupPickerProps {
  packId: PackId;
  annotations: Annotations;
  /** Os itens que mudam (só os que podem ter nota e grupo). */
  paths: readonly string[];
  /** Nome do item, quando é um só. */
  name?: string | undefined;
  variant?: 'ghost' | undefined;
  /** A etiqueta antes do nome: o protótipo só a desenha na barra de seleção. */
  tagIcon?: boolean;
  onNewGroup: () => void;
}

export function GroupPicker({
  packId,
  annotations,
  paths,
  name,
  variant,
  tagIcon = false,
  onNewGroup,
}: GroupPickerProps) {
  const { t } = useTranslation('notasEGrupos');
  const setGroups = useSetGroups(packId);
  const byPath = groupsByPath(annotations);
  const members = membersByGroup(annotations);
  const title = name === undefined ? t('seletor.titulo') : t('seletor.tituloUm', { nome: name });

  const stateOf = (id: string) => {
    const inGroup = paths.filter((path) => byPath.get(path)?.some((group) => group.id === id));
    if (inGroup.length === 0) return false;
    return inGroup.length === paths.length ? true : ('indeterminate' as const);
  };

  return (
    <MenuPrimitive.Root modal={false}>
      <MenuPrimitive.Trigger
        className={buttonVariants({ size: 'sm', ...(variant ? { variant } : {}) })}
        disabled={paths.length === 0}
      >
        {tagIcon ? <Icon icon={Tag} /> : null}
        <span>{t('seletor.botao')}</span>
        <Icon icon={ChevronDown} />
      </MenuPrimitive.Trigger>
      <MenuPrimitive.Portal>
        <MenuPrimitive.Content className="menu annot-pick" align="start" sideOffset={4}>
          <div className="gpick">
            <MenuPrimitive.Label className="gpick__title">{title}</MenuPrimitive.Label>
            {annotations.groups.length === 0 ? (
              <p className="gpick__empty">
                <b>{t('seletor.vazioTitulo')}</b> {t('seletor.vazio')}
              </p>
            ) : (
              <div className="gpick__list">
                {annotations.groups.map((group) => {
                  const checked = stateOf(group.id);
                  return (
                    <MenuPrimitive.CheckboxItem
                      key={group.id}
                      className="gpick__opt annot-pick__item"
                      checked={checked}
                      disabled={setGroups.isPending}
                      onSelect={(event) => {
                        event.preventDefault();
                      }}
                      onCheckedChange={() => {
                        setGroups.mutate(
                          { paths: [...paths], id: group.id, checked: checked !== true },
                          {
                            onError: (error) => {
                              showToast({
                                kind: 'danger',
                                title: appErrorMessage(toAppError(error)),
                              });
                            },
                          },
                        );
                      }}
                    >
                      <span className="check">
                        {/* Só o desenho da caixa: quem é marcado é o item do menu. */}
                        <input
                          type="checkbox"
                          tabIndex={-1}
                          aria-hidden="true"
                          readOnly
                          checked={checked === true}
                          ref={(input) => {
                            if (input) input.indeterminate = checked === 'indeterminate';
                          }}
                        />
                        <span>{group.name}</span>
                      </span>
                      <span className="gpick__n">
                        {t('seletor.mods', { count: members.get(group.id) ?? 0 })}
                      </span>
                    </MenuPrimitive.CheckboxItem>
                  );
                })}
              </div>
            )}
            <div className="gpick__foot">
              <MenuPrimitive.Item asChild onSelect={onNewGroup}>
                <Button size="sm" variant="ghost" icon={Plus}>
                  {t('seletor.novo')}
                </Button>
              </MenuPrimitive.Item>
            </div>
          </div>
        </MenuPrimitive.Content>
      </MenuPrimitive.Portal>
    </MenuPrimitive.Root>
  );
}
