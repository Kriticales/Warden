/**
 * "Editar e combinar" (SPEC T15 "Conflito"): o editor de texto começa com a versão do pack e,
 * abaixo, o que mudou no jogo (início do teste → jogo agora). "Usar este texto" só guarda a
 * escolha; nada vai para o pack até "Trazer selecionados para o pack".
 */
import { useDeferredValue, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { DiffView } from '../../../components/common/DiffView';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogContent } from '../../../components/ui/dialog';
import type { CaptureTexts, CapturedFile } from '../../../lib/ipc/bindings';
import { CodeEditor } from '../../configs/components/CodeEditor';
import { languageOf } from '../../configs/model';
import { SideDiff } from './SideDiff';

export interface MergeEditorDialogProps {
  file: CapturedFile;
  texts: CaptureTexts;
  /** Texto já combinado antes (reabrir o editor). */
  initial: string | null;
  /** O `initial` foi combinado sobre outra versão do pack: avisa e mostra o que ele muda agora. */
  outdated: boolean;
  onUse: (text: string) => void;
  onCancel: () => void;
}

/**
 * O fim de linha do texto que abre: o `lineEnding` da captura vale para as três versões juntas e
 * pode ser só o do jogo. Só um texto sem nenhuma quebra de linha segue o da captura.
 */
function lineSeparatorOf(text: string, captured: string): '\n' | '\r\n' {
  const sample = text.includes('\n') ? text : captured;
  return sample.includes('\r\n') ? '\r\n' : '\n';
}

export function MergeEditorDialog({
  file,
  texts,
  initial,
  outdated,
  onUse,
  onCancel,
}: MergeEditorDialogProps) {
  const { t } = useTranslation('captura');
  const { path } = file;
  const start = initial ?? texts.pack ?? texts.instance ?? '';
  const [text, setText] = useState(start);
  const shownText = useDeferredValue(text);
  const separator = lineSeparatorOf(start, texts.lineEnding);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
    >
      <DialogContent
        size="lg"
        title={t('editor.titulo', { path })}
        description={outdated ? t('editor.descricaoAntigo') : t('editor.descricao')}
        footer={
          <>
            <Button variant="ghost" onClick={onCancel}>
              {t('editor.cancelar')}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                onUse(text);
              }}
            >
              {t('editor.usar')}
            </Button>
          </>
        }
      >
        <div className="stack-3">
          <div className="capture-editor">
            <CodeEditor
              resetKey={path}
              initial={start}
              saved={texts.pack ?? ''}
              language={languageOf(path)}
              readOnly={false}
              lineSeparator={separator}
              ariaLabel={t('editor.rotulo', { path })}
              onChange={setText}
              onCursor={() => undefined}
            />
          </div>
          {outdated ? (
            <DiffView file={t('editor.mudaNoPack')} before={texts.pack ?? ''} after={shownText} />
          ) : null}
          <SideDiff
            title={t('conflito.noJogo')}
            base={texts.base}
            baseExisted={file.beforeSha256 !== null}
            now={texts.instance}
            exists={file.afterSha256 !== null}
          />
        </div>
      </DialogContent>
    </Dialog>
  );
}
