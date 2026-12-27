/**
 * Linha de item da lista de Mods (`design/system/components.js` → `modRow`): seleção, ícone e
 * nome (abre os detalhes), grupos, a nota ou a descrição curta, versão legível, fonte e lado
 * editável na linha.
 * Arquivo inválido: o nome do arquivo, o erro curto e as ações Ver erro e Abrir no editor de
 * texto; os outros itens não são afetados (SPEC T06).
 */
import { FileCode, StickyNote } from 'lucide-react';
import { memo } from 'react';
import { useTranslation } from 'react-i18next';

import { ItemIcon } from '../../../components/common/ItemIcon';
import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { cn } from '../../../lib/cn';
import type {
  InventoryItem,
  ItemSide,
  ModGroup,
  SideChoice,
  UpdateItem,
} from '../../../lib/ipc/bindings';
import { RowUpdate } from '../../updates/RowUpdate';
import { ProblemMark } from '../../diagnostics/components/ProblemMark';
import { GroupChips } from '../annotations/GroupChips';
import '../annotations/annotations.css';
import { ItemMarks, SourceTag } from './marks';

export const SIDE_CHOICES: readonly SideChoice[] = ['both', 'client', 'server'];

/** Valor do `<select>` de lado quando o arquivo tem um lado que o packwiz não conhece. */
export const UNKNOWN_SIDE: ItemSide = 'unknown';

export interface ModRowProps {
  item: InventoryItem;
  selected: boolean;
  /** Índice da linha na tabela (para `aria-rowindex` quando a lista é virtualizada). */
  rowIndex?: number | undefined;
  sideBusy: boolean;
  onToggle: (path: string) => void;
  onOpen: (path: string) => void;
  onSide: (path: string, side: SideChoice) => void;
  onShowError: (item: InventoryItem) => void;
  onOpenFile: (path: string) => void;
  /** O resultado da verificação de atualizações para este item (P1-12). */
  update?: UpdateItem | null | undefined;
  onUpdate?: ((item: InventoryItem) => void) | undefined;
  /** A nota do usuário, que toma o lugar da descrição (SPEC T31). */
  note?: string | undefined;
  /** Os grupos do item; o da seção em que a linha está (`inGroup`) não se repete. */
  groups?: readonly ModGroup[] | undefined;
  inGroup?: string | undefined;
}

export const ModRow = memo(function ModRow({
  item,
  selected,
  rowIndex,
  sideBusy,
  onToggle,
  onOpen,
  onSide,
  onShowError,
  onOpenFile,
  update = null,
  onUpdate,
  note = '',
  groups,
  inGroup,
}: ModRowProps) {
  const { t } = useTranslation('editor');
  const { t: tNotes } = useTranslation('notasEGrupos');
  const invalid = item.state === 'invalid';
  const label = invalid ? (item.fileName ?? item.path) : item.name;
  // O que a coluna pode cortar com reticências fica inteiro na dica.
  const title = invalid ? item.path : item.name;
  const description = rowDescription(item, t);
  const showNote = item.state === 'ok' && note !== '';
  return (
    <tr
      className={cn(
        'modrow',
        invalid && 'modrow--invalid modrow--error',
        item.state === 'outsideIndex' && 'modrow--warn',
      )}
      aria-selected={selected}
      aria-rowindex={rowIndex}
      data-path={item.path}
    >
      <td className="modrow__check">
        <label className="check">
          <input
            type="checkbox"
            checked={selected}
            aria-label={t('mods.tabela.selecionarNome', { name: label })}
            onChange={() => {
              onToggle(item.path);
            }}
          />
        </label>
      </td>
      {/* O arquivo inválido não tem versão, fonte nem lado: o erro usa a linha inteira. */}
      <td colSpan={invalid ? 4 : undefined}>
        <div className="modrow__name">
          {invalid ? (
            <span className="tile modrow__badtile" aria-hidden="true">
              <Icon icon={FileCode} />
            </span>
          ) : (
            <ItemIcon url={item.iconUrl} name={item.name} />
          )}
          <div className="modrow__titles">
            <span className="modrow__line">
              <button
                type="button"
                className="modrow__title"
                title={title}
                onClick={() => {
                  onOpen(item.path);
                }}
              >
                {title}
              </button>
              {groups ? (
                <GroupChips
                  groups={inGroup ? groups.filter((group) => group.id !== inGroup) : groups}
                />
              ) : null}
              <ItemMarks item={item} />
              <ProblemMark path={item.path} />
              {invalid ? (
                <span className="modrow__actions">
                  <Button
                    variant="link"
                    size="sm"
                    onClick={() => {
                      onShowError(item);
                    }}
                  >
                    {t('mods.acoesInvalido.verErro')}
                  </Button>
                  <Button
                    variant="link"
                    size="sm"
                    onClick={() => {
                      onOpenFile(item.path);
                    }}
                  >
                    {t('mods.acoesInvalido.abrirEditor')}
                  </Button>
                </span>
              ) : null}
            </span>
            {showNote ? (
              // O nome vai no `aria-label`: um `.sr-only` por linha é um elemento posicionado a
              // mais, e a rolagem dos 500 itens sente (CA-T31-06).
              <span
                className="modrow__desc modrow__note"
                role="note"
                aria-label={tNotes('linha.nota')}
                title={note}
              >
                <Icon icon={StickyNote} size="sm" />
                <span className="modrow__notetext">{note}</span>
              </span>
            ) : (
              <span className="modrow__desc" title={description}>
                {description}
              </span>
            )}
          </div>
        </div>
      </td>
      {invalid ? null : (
        <>
          <td>
            <span className="modrow__ver" title={item.version ?? undefined}>
              {item.version ?? t('mods.tabela.semVersao')}
            </span>
            {onUpdate ? <RowUpdate item={item} update={update} onUpdate={onUpdate} /> : null}
          </td>
          <td>
            <SourceTag source={item.source} />
          </td>
          <td>
            {item.sideEditable ? (
              <select
                className="select select--sm"
                aria-label={t('mods.tabela.ladoDe', { name: item.name })}
                value={item.side}
                disabled={sideBusy}
                onChange={(event) => {
                  const side = SIDE_CHOICES.find((choice) => choice === event.target.value);
                  if (side) onSide(item.path, side);
                }}
              >
                {item.side === 'unknown' ? (
                  <option value={UNKNOWN_SIDE} disabled>
                    {t('mods.lado.unknown')}
                  </option>
                ) : null}
                {SIDE_CHOICES.map((side) => (
                  <option key={side} value={side}>
                    {t(`mods.lado.${side}`)}
                  </option>
                ))}
              </select>
            ) : (
              <span className="t-xs t-3">{t(`mods.lado.${item.side}`)}</span>
            )}
          </td>
        </>
      )}
    </tr>
  );
});

type EditorT = ReturnType<typeof useTranslation<'editor'>>['t'];

/** A segunda linha: o motivo do problema, ou a descrição do projeto, ou o arquivo. */
function rowDescription(item: InventoryItem, t: EditorT): string {
  if (item.state === 'invalid') return t('mods.marcas.invalidoTexto');
  if (item.state === 'outsideIndex') return t('mods.marcas.foraTexto');
  return item.summary ?? item.fileName ?? '';
}
