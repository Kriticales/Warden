/**
 * Bloco "Nota e grupos" no topo dos detalhes do item (SPEC T31; protótipo `noteBlock`). A nota
 * grava ao sair do campo (e ao fechar o painel); os grupos, na hora. Quando o mod entrou por
 * causa de outro e não tem nota, o "Por que está no pack" automático aparece como dica.
 */
import { Check, Info, StickyNote, X } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Icon } from '../../../components/ui/icon';
import { Tooltip } from '../../../components/ui/tooltip';
import type { Annotations, InventoryItem, PackId } from '../../../lib/ipc/bindings';
import { cn } from '../../../lib/cn';
import { useInventory } from '../api';
import type { DetailBlockProps } from '../details/blocks';
import { useWhyInPack } from '../details/dependencies/api';
import { whyLine } from '../details/dependencies/DependenciesBlock';
import { describeWhy } from '../details/dependencies/why';
import { useSetGroups, useSetNote } from './api';
import { GroupPicker } from './GroupPicker';
import { GroupsDialog } from './GroupsDialog';
import { cleanNote, entryOf, groupsByPath, MAX_NOTE } from './model';
import { Unreadable } from './Unreadable';
import './annotations.css';

/** A partir daqui o contador fica âmbar. */
const NEAR_LIMIT = MAX_NOTE - 20;

export function NoteBlock({ packId, item }: DetailBlockProps) {
  const inventory = useInventory(packId);
  const annotations = inventory.data?.annotations;
  // Arquivo inválido ou fora do índice não faz parte do pack: não leva nota nem grupo.
  if (item.state !== 'ok' || !annotations) return null;
  if (annotations.error !== null) {
    return <Unreadable annotations={annotations} place="details" />;
  }
  return <NoteForm key={item.path} packId={packId} item={item} annotations={annotations} />;
}

function NoteForm({
  packId,
  item,
  annotations,
}: {
  packId: PackId;
  item: InventoryItem;
  annotations: Annotations;
}) {
  const { t } = useTranslation('notasEGrupos');
  const id = useId();
  const saved = entryOf(annotations, item.path)?.note ?? '';
  const [draft, setDraft] = useState<string | null>(null);
  const [focused, setFocused] = useState(false);
  const [creating, setCreating] = useState(false);
  const setNote = useSetNote(packId);
  const setGroups = useSetGroups(packId);
  const value = draft ?? saved;
  const length = Array.from(value).length;
  const groups = groupsByPath(annotations).get(item.path) ?? [];

  // O texto digitado que ainda não está no pack. Fica até gravar: depois de uma falha, a próxima
  // saída do campo (ou o fechar do painel) tenta de novo.
  const pending = useRef<string | null>(null);
  // O que foi enviado e ainda grava: a nota lida ainda é a anterior, então é com este texto que
  // se compara (senão, desfazer durante a gravação não seria enviado).
  const sent = useRef<string | null>(null);
  const send = useRef(setNote.mutate);
  useEffect(() => {
    send.current = setNote.mutate;
  });
  const flush = useRef<() => void>(() => undefined);
  useEffect(() => {
    flush.current = () => {
      const typed = pending.current;
      if (typed === null) return;
      const note = typed.trim();
      if (note === (sent.current ?? saved)) {
        if (sent.current === null) {
          pending.current = null;
          setDraft(null);
        }
        return;
      }
      sent.current = note;
      send.current(
        { path: item.path, note },
        {
          // Só solta o rascunho se ninguém voltou a digitar enquanto gravava.
          onSuccess: () => {
            if (pending.current !== typed) return;
            pending.current = null;
            setDraft(null);
          },
          onSettled: () => {
            sent.current = null;
          },
        },
      );
    };
  });
  useEffect(
    () => () => {
      flush.current();
    },
    [],
  );

  return (
    <section className={cn('note', focused && 'note--editing')} aria-labelledby={`${id}-titulo`}>
      <div className="note__head">
        <h3 className="note__title" id={`${id}-titulo`}>
          <Icon icon={StickyNote} size="sm" />
          {t('bloco.titulo')}
        </h3>
        {setNote.isSuccess && draft === null ? (
          <span className="note__saved" role="status">
            <Icon icon={Check} size="sm" />
            {t('bloco.salvo')}
          </span>
        ) : null}
      </div>
      <div className="note__field">
        <div className="note__lblrow">
          <label className="field__label" htmlFor={id}>
            {t('bloco.rotulo')}
          </label>
          {focused || length > 0 ? (
            <span
              className={cn('note__count', length >= NEAR_LIMIT && 'note__count--near')}
              id={`${id}-contador`}
            >
              {t('bloco.contador', { n: length, max: MAX_NOTE })}
              <span className="sr-only">{t('bloco.caracteres')}</span>
            </span>
          ) : null}
        </div>
        <textarea
          id={id}
          className="textarea note__ta"
          rows={2}
          value={value}
          placeholder={t('bloco.exemplo')}
          aria-describedby={`${focused || length > 0 ? `${id}-contador ` : ''}${id}-dica`}
          onFocus={() => {
            setFocused(true);
          }}
          onChange={(event) => {
            const next = cleanNote(event.target.value);
            pending.current = next;
            setDraft(next);
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              event.currentTarget.blur();
            }
          }}
          onBlur={() => {
            setFocused(false);
            flush.current();
          }}
        />
        <span className="field__hint" id={`${id}-dica`}>
          {t('bloco.dica')}
        </span>
      </div>
      <div className="note__groups">
        <span className="note__glbl">{t('bloco.grupos')}</span>
        <span className="note__chips">
          {groups.length === 0 ? (
            <span className="t-sm t-3">{t('bloco.nenhum')}</span>
          ) : (
            groups.map((group) => (
              <span key={group.id} className="gchip gchip--rm">
                <span className="gchip__mark" aria-hidden="true" />
                <span>{group.name}</span>
                <Tooltip content={t('bloco.tirar', { nome: group.name })}>
                  <button
                    type="button"
                    className="gchip__x"
                    aria-label={t('bloco.tirar', { nome: group.name })}
                    disabled={setGroups.isPending}
                    onClick={() => {
                      setGroups.mutate({ paths: [item.path], id: group.id, checked: false });
                    }}
                  >
                    <Icon icon={X} size="sm" />
                  </button>
                </Tooltip>
              </span>
            ))
          )}
        </span>
        <GroupPicker
          packId={packId}
          annotations={annotations}
          paths={[item.path]}
          name={item.name}
          variant="ghost"
          onNewGroup={() => {
            setCreating(true);
          }}
        />
      </div>
      {setNote.isError ? <ErrorPanel compact error={setNote.error} /> : null}
      {setGroups.isError ? <ErrorPanel compact error={setGroups.error} /> : null}
      {value === '' ? <DependencyHint packId={packId} path={item.path} /> : null}
      <GroupsDialog
        packId={packId}
        annotations={annotations}
        open={creating}
        onOpenChange={setCreating}
      />
    </section>
  );
}

/** "Por que está no pack: exigido por…", só para quem entrou por causa de outro mod. */
function DependencyHint({ packId, path }: { packId: PackId; path: string }) {
  const { t } = useTranslation('notasEGrupos');
  const { t: tGraph } = useTranslation('grafo');
  const why = useWhyInPack(packId, path, true);
  if (why.data?.why.kind !== 'requiredBy') return null;
  const [first] = describeWhy(why.data);
  if (!first) return null;
  return (
    <p className="annot-why t-sm t-2">
      <Icon icon={Info} size="sm" />
      <span>
        <b>{t('bloco.porque')}</b> {whyLine(first, tGraph)}
      </span>
    </p>
  );
}
