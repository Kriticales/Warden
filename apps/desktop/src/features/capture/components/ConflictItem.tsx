/**
 * O mesmo arquivo mudou no pack e no jogo (SPEC T15 "Conflito"; CA-T15-05): as duas mudanças a
 * partir do início do teste, lado a lado, e a escolha: "Manter a do pack", "Usar a do jogo",
 * "Juntar as duas" (quando as chaves mudadas são diferentes) e "Editar e combinar".
 */
import { Suspense, lazy, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { LoadingState } from '../../../components/common/LoadingState';
import { Button } from '../../../components/ui/button';
import type {
  CaptureFileView,
  CaptureResolution,
  CaptureTexts,
  PackId,
} from '../../../lib/ipc/bindings';
import { Choice } from '../../settings/components/fields';
import { useCaptureTexts } from '../api';
import { canCombine } from '../model';
import { SideDiff } from './SideDiff';

// O editor (CodeMirror) só carrega quando a pessoa escolhe "Editar e combinar".
const MergeEditorDialog = lazy(() =>
  import('./MergeEditorDialog').then((module) => ({ default: module.MergeEditorDialog })),
);

export interface ConflictItemProps {
  packId: PackId;
  sessionId: string;
  view: CaptureFileView;
  choice: CaptureResolution;
  /** A escolha que deixou de valer porque o arquivo mudou no pack depois dela. */
  outdated: CaptureResolution | null;
  /** `packSha256`: a versão do pack em que a escolha se baseou, se não for a da `view`. */
  onChoose: (choice: CaptureResolution, packSha256?: string | null) => void;
}

/** O editor aberto, preso aos textos do momento em que abriu (o pack pode mudar enquanto isso). */
interface Editing {
  texts: CaptureTexts;
  /** Texto já combinado antes (`null`: começa do pack). */
  initial: string | null;
  /** O texto combinado antes partiu de outra versão do pack. */
  outdated: boolean;
}

export function ConflictItem({
  packId,
  sessionId,
  view,
  choice,
  outdated,
  onChoose,
}: ConflictItemProps) {
  const { t } = useTranslation('captura');
  const path = view.file.path;
  const texts = useCaptureTexts(packId, sessionId, path);
  const [editing, setEditing] = useState<Editing | null>(null);
  const mergeable = view.conflict?.mergeable ?? false;
  const name = `conflito-${path}`;
  const edited = choice.kind === 'edited' ? choice.text : null;
  const outdatedText = outdated?.kind === 'edited' ? outdated.text : null;

  const notText = texts.isSuccess && !canCombine(view.file, texts.data);
  const canEdit = texts.isSuccess && !notText;

  const openEditor = (initial: string | null) => {
    if (!texts.isSuccess || notText) return;
    setEditing({
      texts: texts.data,
      initial,
      outdated: outdatedText !== null || texts.data.packSha256 !== view.packSha256,
    });
  };

  return (
    <div className="change-item change-item--conflict">
      <div className="stack-2">
        <div className="t-sm t-strong path">{path}</div>
        {texts.isPending ? (
          <LoadingState inline label={t('conflito.carregando')} />
        ) : texts.isError ? (
          <ErrorPanel compact error={texts.error} />
        ) : (
          <div className="grid-2">
            <SideDiff
              title={t('conflito.noPack')}
              base={texts.data.base}
              baseExisted={view.file.beforeSha256 !== null}
              now={texts.data.pack}
              exists={texts.data.packSha256 !== null}
            />
            <SideDiff
              title={t('conflito.noJogo')}
              base={texts.data.base}
              baseExisted={view.file.beforeSha256 !== null}
              now={texts.data.instance}
              exists={view.file.afterSha256 !== null}
            />
          </div>
        )}
        <fieldset className="capture-choices">
          <legend className="sr-only">{t('conflito.legenda', { path })}</legend>
          <div className="choice-list choice-list--2">
            <Choice
              name={name}
              title={t('conflito.manter')}
              desc={t('conflito.manterDesc')}
              checked={choice.kind === 'keepPack'}
              onSelect={() => {
                onChoose({ kind: 'keepPack' });
              }}
            />
            <Choice
              name={name}
              title={t('conflito.usar')}
              desc={t('conflito.usarDesc')}
              checked={choice.kind === 'take'}
              onSelect={() => {
                onChoose({ kind: 'take' });
              }}
            />
            {mergeable ? (
              <Choice
                name={name}
                title={t('conflito.juntar')}
                desc={t('conflito.juntarDesc')}
                checked={choice.kind === 'merge'}
                onSelect={() => {
                  onChoose({ kind: 'merge' });
                }}
              />
            ) : null}
            <Choice
              name={name}
              title={t('conflito.editar')}
              desc={notText ? t('conflito.editarSemTexto') : t('conflito.editarDesc')}
              checked={choice.kind === 'edited'}
              disabled={!canEdit}
              onSelect={() => {
                openEditor(null);
              }}
            />
          </div>
        </fieldset>
        {outdatedText !== null ? (
          <div className="t-sm row row--wrap">
            <p className="t-warn">
              {notText ? t('conflito.combinadoSemTexto') : t('conflito.combinadoAntigo')}
            </p>
            <Button
              variant="link"
              disabled={!canEdit}
              onClick={() => {
                openEditor(outdatedText);
              }}
            >
              {t('conflito.reabrirAntigo')}
            </Button>
          </div>
        ) : outdated ? (
          <p className="t-sm t-warn">{t('item.mudouNoPack')}</p>
        ) : null}
        {edited !== null ? (
          <p className="t-sm t-2 row row--wrap">
            <span>{t('conflito.combinado')}</span>
            <Button
              variant="link"
              disabled={!canEdit}
              onClick={() => {
                openEditor(edited);
              }}
            >
              {t('conflito.reabrir')}
            </Button>
          </p>
        ) : null}
      </div>
      {editing ? (
        <Suspense fallback={<LoadingState inline label={t('conflito.carregando')} />}>
          <MergeEditorDialog
            file={view.file}
            texts={editing.texts}
            initial={editing.initial}
            outdated={editing.initial !== null && editing.outdated}
            onUse={(text) => {
              setEditing(null);
              onChoose({ kind: 'edited', text }, editing.texts.packSha256);
            }}
            onCancel={() => {
              setEditing(null);
            }}
          />
        </Suspense>
      ) : null}
    </div>
  );
}
