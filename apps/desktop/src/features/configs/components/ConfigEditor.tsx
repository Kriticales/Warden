/**
 * O editor de um arquivo (SPEC T12; protótipo `.editor`): barra com o nome, a origem e as
 * ações; avisos contextuais; o CodeMirror; e o rodapé com o estado do arquivo.
 *
 * Salvar (CA-T12-03, CA-T12-05):
 * - mostra as diferenças antes de gravar, se a configuração `configDiffBeforeSave` estiver ligada;
 * - grava com o `hash` da leitura. Se o arquivo mudou fora do Warden, nada é gravado e a pessoa
 *   escolhe: Recarregar (descarta o que escreveu), Ver diferenças ou Sobrescrever.
 *
 * O texto vive no CodeMirror; aqui só se guarda a cópia para saber se há alterações. A leitura
 * em que o texto se baseia (`base`) só muda por escolha da pessoa ou depois de gravar.
 *
 * Formulário (C-04, `../form/`): o mesmo texto visto como campos. A edição pelo formulário troca
 * o texto daqui (com só o valor mudado), e salvar segue o mesmo caminho do texto. "Restaurar
 * padrão" (C-06, `../form/defaults/`), por chave ou pelo menu ⋯ do arquivo, mostra a diferença
 * e então troca o texto daqui do mesmo jeito. O que ainda está sendo digitado num campo do
 * formulário conta como alteração não salva (`pending`), e salvar o aplica antes (`flush`).
 *
 * `addon` é o ponto de extensão do editor de scripts (C-07; SPEC T26): extensões do CodeMirror,
 * peças na barra, um aviso, um painel abaixo do texto e o nome do formato no rodapé.
 */
import type { Extension } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { Info, RotateCcw, Save, Search, TriangleAlert } from 'lucide-react';
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../../components/common/ConfirmDialog';
import { DiffView } from '../../../components/common/DiffView';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { Dialog, DialogClose, DialogContent } from '../../../components/ui/dialog';
import { dismissToast, showToast } from '../../../components/ui/toast';
import { formatBytes } from '../../../lib/format';
import type {
  AppError,
  ConfigContent,
  ConfigField,
  ConfigOrigin,
  PackId,
} from '../../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../../lib/ipc/errors';
import { commandError } from '../../../lib/ipc/query';
import { useConfigWrite } from '../api';
import {
  ConfigFormView,
  type ConfigFormHandle,
  type FormPackDiff,
  type RefusedField,
  FallbackNotice,
  FormPending,
  ModeSwitch,
  TextOnlyNotice,
  useFormEditor,
} from '../form/ConfigForm';
import { FileDefaultsMenu } from '../form/defaults/FileDefaultsMenu';
import { RestoreDialog, type RestoreRequest } from '../form/defaults/RestoreDialog';
import { CopyToDefaultconfigs, PreserveOption } from '../form/FileActions';
import { setEditorMode, useEditorMode, type EditorMode } from '../form/model';
import { baseName, formatKey, languageOf, noticesFor } from '../model';
import {
  CodeEditor,
  changedLineNumbers,
  type CodeEditorHandle,
  type LineRequest,
} from './CodeEditor';

/** O que o editor oferece às peças do `addon`. */
export interface EditorAddonApi {
  dirty: boolean;
  saving: boolean;
  /** Grava sem perguntar nada. `true` se gravou (ou nada havia a gravar). */
  save: () => Promise<boolean>;
  /** Leva o cursor à linha (e coluna) pelo `goTo` do editor de texto. */
  goTo: (line: number, column?: number) => void;
  view: () => EditorView | null;
  /** Muda a cada `EditorView` criado: o que foi enviado ao anterior precisa ir de novo. */
  viewVersion: number;
}

/** Ponto de extensão do editor (o editor de scripts, C-07). */
export interface EditorAddon {
  extensions: Extension;
  /** Depois da etiqueta da origem. */
  barStart?: (api: EditorAddonApi) => ReactNode;
  /** Antes de Buscar e Salvar. */
  barEnd?: (api: EditorAddonApi) => ReactNode;
  /** Abaixo dos avisos. */
  notice?: (api: EditorAddonApi) => ReactNode;
  /** Entre o texto e o rodapé. */
  panel?: (api: EditorAddonApi) => ReactNode;
  /** Formato no rodapé ("JavaScript · KubeJS 6"). */
  formatLabel?: string;
  /**
   * Depois de cada gravação bem-sucedida, com o `hash` do arquivo antes e depois. A gravação só
   * termina (e `save` só responde) quando a promessa termina: o editor de scripts copia aqui o
   * script salvo no pack para a instância de teste com o jogo aberto.
   */
  onSaved?: (saved: AddonSaved) => Promise<void>;
}

/** O que `onSaved` recebe. */
export interface AddonSaved {
  /** `hash` da leitura em que o texto se baseava (o arquivo antes de gravar). */
  previousHash: string;
  /** `hash` depois de gravar. */
  hash: string;
}

/** Uma peça do `addon` (desenhada como componente, para ler a API só no próprio render). */
function AddonSlot({
  render,
  api,
}: {
  render: ((api: EditorAddonApi) => ReactNode) | undefined;
  api: EditorAddonApi;
}) {
  return render ? <>{render(api)}</> : null;
}

/** O que a página usa para não perder alterações ao trocar de arquivo ou de seção. */
export interface EditorGuard {
  dirty: boolean;
  /**
   * Grava sem perguntar nada. `true` se gravou (ou nada havia a gravar). Se um valor do
   * formulário não serve, `onRefused` recebe o campo (as outras falhas o editor mostra).
   */
  save: (onRefused: (field: RefusedField) => void) => Promise<boolean>;
  /** Volta ao texto salvo, sem perguntar nada. */
  discard: () => void;
}

export interface ConfigEditorProps {
  packId: PackId;
  origin: ConfigOrigin;
  /** A leitura mais recente do disco (muda sozinha quando o arquivo muda por fora). */
  file: ConfigContent;
  loader: string | null;
  minecraft: string | null;
  /** Mostrar as diferenças antes de gravar (Configurações). */
  showDiff: boolean;
  onGuard: (guard: EditorGuard | null) => void;
  /** Linha para ir (resultado da busca em todas as configs, C-05). */
  goTo?: LineRequest | null;
  addon?: EditorAddon | null;
  /** O nome na barra (o nome amigável das preferências pessoais); sem ele, o do arquivo. */
  title?: string | undefined;
  /** A faixa abaixo da barra: para onde o arquivo vai (pack, teste, pessoal; SPEC T12). */
  band?: ReactNode;
  /** Peças da barra antes de Salvar (o botão Detalhes da seção). */
  headActions?: ReactNode;
  /** As diferenças com o outro lado (teste × pack), por chave e o texto do outro lado. */
  packDiff?: EditorPackDiff | null;
  ref?: Ref<CodeEditorHandle>;
}

/** As diferenças do arquivo aberto com o outro lado (ADR-0067). */
export interface EditorPackDiff extends FormPackDiff {
  /** O texto do pack, para marcar no Texto as linhas diferentes (só com o teste aberto). */
  packText: string | null;
}

/** A leitura em que o texto do editor se apoia. */
interface Base {
  text: string;
  hash: string;
  readOnly: boolean;
  lineEnding: ConfigContent['lineEnding'];
  /**
   * A leitura que estava na tela quando a última gravação terminou: é de antes dela e não conta
   * como mudança por fora, enquanto a leitura nova não chega aqui.
   */
  outdated: ConfigContent | null;
}

function baseOf(content: ConfigContent): Base {
  return {
    text: content.text ?? '',
    hash: content.hash,
    readOnly: content.readOnly !== null,
    lineEnding: content.lineEnding,
    outdated: null,
  };
}

type Dialogs = 'none' | 'save' | 'diff' | 'reload' | 'overwrite' | 'discard';

function isChangedOnDisk(error: unknown): boolean {
  const code = commandError(error)?.code;
  return code?.domain === 'project' && code.code === 'FILE_CHANGED_ON_DISK';
}

/** O aviso fixo da falha de gravação de cada arquivo. Fora do componente, porque o editor é refeito
 * quando se volta ao arquivo, e a próxima tentativa ainda tem de fechar o aviso. */
const failureToasts = new Map<string, number>();

/** Chama `then` quando `element` estiver numa parte escondida (já agora, se estiver). */
function whenHidden(element: HTMLElement, then: () => void): () => void {
  const check = () => {
    if (element.closest('[hidden]')) then();
  };
  const observer = new MutationObserver(check);
  for (let node: HTMLElement | null = element; node; node = node.parentElement) {
    observer.observe(node, { attributeFilter: ['hidden'] });
  }
  check();
  return () => {
    observer.disconnect();
  };
}

export function ConfigEditor({
  packId,
  origin,
  file,
  loader,
  minecraft,
  showDiff,
  onGuard,
  goTo = null,
  addon = null,
  title,
  band = null,
  headActions = null,
  packDiff = null,
  ref,
}: ConfigEditorProps) {
  const { t } = useTranslation('configs');
  const write = useConfigWrite(packId);
  const editor = useRef<CodeEditorHandle>(null);
  useImperativeHandle(ref, () => ({
    openSearch: () => editor.current?.openSearch(),
    focus: () => editor.current?.focus(),
    replaceAll: (text) => editor.current?.replaceAll(text),
    view: () => editor.current?.view() ?? null,
  }));

  // O `addon` mais novo, sem refazer a gravação quando ele muda.
  const onSaved = useRef(addon?.onSaved);
  useEffect(() => {
    onSaved.current = addon?.onSaved;
  });

  const name = baseName(file.path);
  const fileKey = `${packId}:${origin}:${file.path}`;
  const [base, setBase] = useState(() => baseOf(file));
  // Da leitura em que o texto se apoia, não da mais nova: se outro programa troca o arquivo por
  // algo que não se edita, o que foi digitado continua contando como alteração não salva.
  const readOnly = base.readOnly;
  const lostEditing = !readOnly && file.readOnly !== null;
  const [text, setText] = useState(base.text);
  const [resetKey, setResetKey] = useState(0);
  const [cursor, setCursor] = useState({ line: 1, column: 1 });
  const [dialog, setDialog] = useState<Dialogs>('none');
  const [restoring, setRestoring] = useState<RestoreRequest | null>(null);
  const section = useRef<HTMLElement>(null);
  const form = useRef<ConfigFormHandle>(null);
  // Um campo do formulário tem um valor digitado que ainda não está em `text`.
  const [drafting, setDrafting] = useState(false);
  // Muda quando a pessoa descarta: os campos do formulário esquecem o que foi digitado.
  const [formReset, setFormReset] = useState(0);
  const pending = !readOnly && (text !== base.text || drafting);
  // Não é o `isPending` da gravação: ele muda num desenho e a `base` em outro, e entre os dois o
  // aviso de conflito piscaria. Este estado termina junto com a `base`.
  const [saving, setSaving] = useState(false);
  // A última gravação que falhou, até a próxima tentativa, o descarte ou a releitura do arquivo.
  const [failure, setFailure] = useState<{ error: AppError } | null>(null);
  // O arquivo no disco já não é aquele em que o texto se baseia.
  const external = !saving && file.hash !== base.hash && file !== base.outdated;
  const conflict = external && pending;
  const language = languageOf(file.path);
  const lineEnding = lostEditing ? base.lineEnding : file.lineEnding;
  const lineSeparator = lineEnding === 'crlf' ? '\r\n' : '\n';
  const [mode] = useEditorMode();
  const formState = useFormEditor({
    packId,
    path: file.path,
    text,
    editable: !readOnly,
    active: mode === 'form',
  });
  // A edição pelo formulário não foi confirmada: este arquivo fica no texto, com o motivo.
  const [fallback, setFallback] = useState<unknown>(null);
  const showForm = mode === 'form' && formState.status === 'ready' && fallback === null;
  const formWaiting =
    mode === 'form' &&
    fallback === null &&
    (formState.status === 'loading' || formState.status === 'error');
  // Pedidos daqui ("Editar este trecho como texto" e o erro de script clicado, C-07): a linha a
  // mostrar no texto. Vale até chegar um pedido novo da página (`over` guarda qual era o dela);
  // os números são negativos para não coincidir com os da página.
  const [textLine, setTextLine] = useState<(LineRequest & { over: number | undefined }) | null>(
    null,
  );
  const nextLine: LineRequest | null =
    textLine !== null && textLine.over === goTo?.request ? textLine : goTo;
  // O pedido já atendido não vai para o editor recriado ao voltar do formulário para o texto.
  const [appliedLine, setAppliedLine] = useState<number | null>(null);
  const lineTarget = nextLine !== null && nextLine.request !== appliedLine ? nextLine : null;
  const pageRequest = goTo?.request;
  const requestLine = useCallback(
    (line: number, column?: number) => {
      setTextLine((previous) => ({
        line,
        ...(column === undefined ? {} : { column }),
        request: Math.min(previous?.request ?? 0, 0) - 1,
        over: pageRequest,
      }));
    },
    [pageRequest],
  );

  const reloadFrom = (content: ConfigContent) => {
    const next = baseOf(content);
    setFailure(null);
    setBase(next);
    setText(next.text);
    setResetKey((key) => key + 1);
  };

  // Mudou por fora e não há nada a perder: acompanha o disco sem perguntar.
  if (external && !pending) {
    reloadFrom(file);
  }

  // A leitura na tela, para a gravação saber qual era quando terminou.
  const shown = useRef(file);
  useEffect(() => {
    shown.current = file;
  });

  const doWrite = useCallback(
    async (expectedHash: string, body: string): Promise<boolean> => {
      setSaving(true);
      setFailure(null);
      const earlier = failureToasts.get(fileKey);
      if (earlier !== undefined) dismissToast(earlier);
      let written = false;
      try {
        const saved = await write.mutateAsync({
          origin,
          path: file.path,
          text: body,
          expectedHash,
        });
        written = true;
        const outdated = shown.current;
        setBase((previous) => ({ ...previous, text: body, hash: saved.hash, outdated }));
        setSaving(false);
        setDialog('none');
        showToast({
          kind: saved.changed ? 'ok' : 'info',
          title: t(saved.changed ? 'editor.salvoToast' : 'editor.semMudanca', { arquivo: name }),
        });
        await onSaved.current?.({ previousHash: expectedHash, hash: saved.hash });
        return true;
      } catch (error) {
        setSaving(false);
        setDialog('none');
        if (!written) setFailure({ error: toAppError(error) });
        return false;
      }
    },
    [write, origin, file.path, fileKey, name, t],
  );

  // O erro é desenhado dentro do editor. Se a moldura do pack o esconde (antes da gravação, ou
  // depois, quando ela mesma descobre que a pasta sumiu), ele vai para um aviso fixo, um por falha.
  const warned = useRef<object | null>(null);
  useEffect(() => {
    if (!failure || !pending || !section.current) return;
    return whenHidden(section.current, () => {
      if (warned.current === failure) return;
      warned.current = failure;
      const toast = showToast({
        kind: 'danger',
        title: t('editor.erroGravar', { arquivo: name }),
        text: appErrorMessage(failure.error),
        persistent: true,
      });
      failureToasts.set(fileKey, toast);
    });
  }, [failure, pending, fileKey, name, t]);

  // Sempre a versão mais nova, sem refazer o registro a cada tecla.
  const latest = useRef({ text, base, doWrite });
  useEffect(() => {
    latest.current = { text, base, doWrite };
  });

  /** O texto com tudo o que foi digitado, inclusive nos campos; `null` se algum valor não serve. */
  const flush = useCallback(
    async (onRefused?: (field: RefusedField) => void) =>
      form.current ? form.current.flush(onRefused) : latest.current.text,
    [],
  );
  /** Grava sem perguntar nada. `true` se gravou (ou nada havia a gravar). */
  const saveNow = useCallback(
    async (onRefused?: (field: RefusedField) => void): Promise<boolean> => {
      const body = await flush(onRefused);
      if (body === null) return false;
      const current = latest.current;
      return body === current.base.text ? true : current.doWrite(current.base.hash, body);
    },
    [flush],
  );

  // Um pedido por vez: outro Ctrl+S enquanto os campos são aplicados ou o arquivo é gravado não
  // grava de novo.
  const requested = useRef(false);
  const requestSave = async () => {
    if (!pending || saving || conflict || requested.current) {
      return;
    }
    requested.current = true;
    try {
      if (!showDiff) {
        await saveNow();
        return;
      }
      const body = await flush();
      if (body !== null && body !== latest.current.base.text) setDialog('save');
    } finally {
      requested.current = false;
    }
  };

  /** Troca o modo depois de levar para o texto o que está nos campos. */
  const switchMode = useCallback(
    async (next: EditorMode) => {
      if ((await flush()) === null) return;
      setFallback(null);
      setEditorMode(next);
    },
    // `setFallback` não muda; o lint do compilador do React pede a dependência escrita.
    [flush, setFallback],
  );
  // Estáveis: mudar a função refaria todas as linhas do formulário.
  const openAsText = useCallback(
    (line: number) => {
      requestLine(line);
      void switchMode('text');
    },
    [requestLine, switchMode],
  );
  const restoreKey = useCallback((field: ConfigField) => {
    setRestoring({ kind: 'key', key: field.key });
  }, []);

  const discard = useCallback(() => {
    const saved = latest.current.base.text;
    if (editor.current) {
      editor.current.replaceAll(saved);
    } else {
      setText(saved);
    }
    setFormReset((key) => key + 1);
    setFailure(null);
  }, []);

  useEffect(() => {
    onGuard({ dirty: pending, save: saveNow, discard });
  }, [pending, saveNow, discard, onGuard]);
  useEffect(
    () => () => {
      onGuard(null);
    },
    [onGuard],
  );

  // Ctrl+S em qualquer ponto da tela, dentro do editor inclusive: o CodeMirror não tem atalho
  // próprio para salvar, e o evento sobe até aqui. Um só ouvinte = uma só gravação.
  const save = useRef(requestSave);
  useEffect(() => {
    save.current = requestSave;
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
        event.preventDefault();
        void save.current();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, []);

  const addonView = useCallback(() => editor.current?.view() ?? null, []);
  const [viewVersion, setViewVersion] = useState(0);
  const api = useMemo<EditorAddonApi>(
    () => ({
      dirty: pending,
      saving,
      save: saveNow,
      goTo: requestLine,
      view: addonView,
      viewVersion,
    }),
    [pending, saving, saveNow, requestLine, addonView, viewVersion],
  );

  // Compara o arquivo inteiro: só quando o texto muda (nunca pelo cursor) e sem segurar a tecla.
  // O valor adiado pode ser de antes da mudança: a primeira tecla conta o texto novo, e texto igual
  // ao salvo (gravou, descartou) é zero na hora.
  const deferred = useDeferredValue(text);
  const counted = deferred === base.text ? text : deferred;
  const countedLines = useMemo(
    () => changedLineNumbers(base.text, counted).length,
    [base.text, counted],
  );
  const changedLines = text === base.text ? 0 : countedLines;
  const notices = noticesFor({ path: file.path, origin, loader, minecraft });
  const writeError =
    write.isError && !isChangedOnDisk(write.error) && commandError(write.error) !== null
      ? write.error
      : null;
  const format = formatKey(language);

  return (
    <section ref={section} className="editor cfg-editor" aria-label={t('editor.area')}>
      <div className="editor__bar cfg-edhead">
        <span className="cfg-edhead__t">
          <span className="cfg-edhead__name">{title ?? name}</span>
          <span className="cfg-edhead__path" title={file.path}>
            <span className="editor__file">{file.path}</span>
          </span>
        </span>
        <span className="sr-only">
          {origin === 'instance' ? t('instancia.etiqueta') : t('pack.etiqueta')}
        </span>
        <AddonSlot render={addon?.barStart} api={api} />
        <AddonSlot render={addon?.barEnd} api={api} />
        {readOnly ? (
          headActions
        ) : (
          <>
            <ModeSwitch
              mode={mode}
              state={formState}
              onChange={(next) => {
                void switchMode(next);
              }}
            />
            {showForm ? (
              <FileDefaultsMenu
                items={formState.form.items}
                onRestoreFile={() => {
                  setRestoring({ kind: 'file' });
                }}
              />
            ) : null}
            {showForm || formWaiting ? null : (
              <Button
                size="sm"
                variant="ghost"
                icon={Search}
                onClick={() => editor.current?.openSearch()}
              >
                {t('editor.buscar')}
              </Button>
            )}
            {headActions}
            {pending ? (
              <Button
                size="sm"
                variant="ghost"
                icon={RotateCcw}
                disabled={saving}
                onClick={() => {
                  setDialog('discard');
                }}
              >
                {t('editor.descartar')}
              </Button>
            ) : null}
            <Button
              size="sm"
              variant="primary"
              icon={Save}
              disabled={!pending || conflict}
              loading={saving}
              onClick={() => {
                void requestSave();
              }}
            >
              {saving ? t('editor.salvando') : t('editor.salvar')}
            </Button>
          </>
        )}
      </div>

      {band}
      {conflict ? (
        <div className="cfg-editor__notice">
          <Alert
            kind="danger"
            title={t('conflito.titulo')}
            actions={
              <>
                <Button
                  size="sm"
                  onClick={() => {
                    setDialog('reload');
                  }}
                >
                  {t('conflito.recarregar')}
                </Button>
                {/* O Rust não grava por cima de um arquivo que não se edita; o motivo aparece
                    no aviso de só leitura, logo abaixo. */}
                {lostEditing ? null : (
                  <>
                    <Button
                      size="sm"
                      onClick={() => {
                        setDialog('diff');
                      }}
                    >
                      {t('conflito.ver')}
                    </Button>
                    <Button
                      size="sm"
                      variant="danger-ghost"
                      onClick={() => {
                        setDialog('overwrite');
                      }}
                    >
                      {t('conflito.sobrescrever')}
                    </Button>
                  </>
                )}
              </>
            }
          >
            {t(lostEditing ? 'conflito.textoSemEdicao' : 'conflito.texto', { arquivo: file.path })}
          </Alert>
        </div>
      ) : null}
      {writeError ? (
        <div className="cfg-editor__notice">
          <ErrorPanel title={t('editor.erroGravar', { arquivo: name })} error={writeError} />
        </div>
      ) : null}
      {file.readOnly ? (
        <div className="cfg-editor__notice">
          <Alert kind="info" compact>
            {t(`somenteLeitura.${file.readOnly}`, { tamanho: formatBytes(file.size) })}
          </Alert>
        </div>
      ) : null}
      {notices.length > 0 ? (
        <ul className="cfg-editor__notices" aria-label={t('avisos.rotulo')}>
          {notices.map((notice) => (
            <li key={notice}>
              {notice === 'serverconfig' ? (
                <TriangleAlert className="icon icon--sm" aria-hidden="true" />
              ) : (
                <Info className="icon icon--sm" aria-hidden="true" />
              )}
              {t(`avisos.${notice}`)}
              {notice === 'serverconfig' ? (
                <CopyToDefaultconfigs packId={packId} path={file.path} dirty={pending} />
              ) : notice === 'options' ? (
                <PreserveOption packId={packId} path={file.path} />
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
      <AddonSlot render={addon?.notice} api={api} />

      {mode === 'form' && fallback !== null ? (
        <div className="cfg-editor__notice">
          <FallbackNotice error={fallback} />
        </div>
      ) : mode === 'form' && formState.status === 'textOnly' && formState.reason ? (
        <div className="cfg-editor__notice">
          <TextOnlyNotice reason={formState.reason} />
        </div>
      ) : null}

      {/* Só o pedido da página vai para o formulário: os daqui (`textLine`) são para o texto. */}
      {showForm ? (
        <ConfigFormView
          ref={form}
          form={formState.form}
          resetKey={formReset}
          onDrafting={setDrafting}
          path={file.path}
          text={text}
          onText={setText}
          onOpenText={openAsText}
          onFallback={setFallback}
          onRestore={restoreKey}
          goTo={lineTarget === goTo ? goTo : null}
          onGoTo={setAppliedLine}
          pack={packDiff}
        />
      ) : formWaiting ? (
        <FormPending state={formState} />
      ) : readOnly && file.text === null ? (
        <p className="cfg-editor__empty t-sm t-2">
          {t(`somenteLeitura.${file.readOnly === 'tooLarge' ? 'tooLargeSemTexto' : 'binary'}`, {
            tamanho: formatBytes(file.size),
          })}
        </p>
      ) : (
        <CodeEditor
          ref={editor}
          resetKey={`${file.path}:${origin}:${String(resetKey)}`}
          initial={text}
          saved={base.text}
          compareTo={packDiff?.side === 'test' ? packDiff.packText : null}
          language={language}
          readOnly={readOnly}
          lineSeparator={lineSeparator}
          ariaLabel={t('editor.rotuloTexto', { arquivo: file.path })}
          onChange={setText}
          onCursor={(line, column) => {
            setCursor({ line, column });
          }}
          onViewReady={() => {
            setViewVersion((version) => version + 1);
          }}
          goTo={lineTarget}
          onGoTo={setAppliedLine}
          {...(addon ? { extensions: addon.extensions } : {})}
        />
      )}
      <AddonSlot render={addon?.panel} api={api} />

      <div className="editor__foot">
        {pending ? (
          <span className="t-warn" role="status">
            {changedLines > 0
              ? t('editor.naoSalvo', { count: changedLines })
              : t('editor.naoSalvoSemLinhas')}
          </span>
        ) : (
          <span>{t('editor.salvo')}</span>
        )}
        <span className="grow" />
        <span>
          {t('editor.rodape', {
            formato: addon?.formatLabel ?? t(`formato.${format}`),
            fimDeLinha: t(`fimDeLinha.${lineEnding}`),
            linha: cursor.line,
            coluna: cursor.column,
          })}
        </span>
      </div>

      <Dialog
        open={dialog === 'save'}
        onOpenChange={(open) => {
          if (!open) setDialog('none');
        }}
      >
        <DialogContent
          size="lg"
          title={t('salvarDialogo.titulo', { arquivo: name })}
          description={`${t('salvarDialogo.sub')} ${t('salvarDialogo.desligar')}`}
          footer={
            <>
              <DialogClose asChild>
                <Button variant="ghost">{t('salvarDialogo.continuar')}</Button>
              </DialogClose>
              <Button
                variant="primary"
                icon={Save}
                loading={saving}
                onClick={() => {
                  void doWrite(base.hash, text);
                }}
              >
                {t('salvarDialogo.confirmar')}
              </Button>
            </>
          }
        >
          <DiffView file={file.path} before={base.text} after={text} />
        </DialogContent>
      </Dialog>

      <Dialog
        open={dialog === 'diff'}
        onOpenChange={(open) => {
          if (!open) setDialog('none');
        }}
      >
        <DialogContent
          size="lg"
          title={t('conflito.verTitulo')}
          description={t('conflito.verSub')}
          footer={
            <>
              <DialogClose asChild>
                <Button variant="ghost">{t('conflito.voltar')}</Button>
              </DialogClose>
              <Button
                variant="danger"
                onClick={() => {
                  setDialog('overwrite');
                }}
              >
                {t('conflito.sobrescrever')}
              </Button>
            </>
          }
        >
          <DiffView file={file.path} before={file.text ?? ''} after={text} />
        </DialogContent>
      </Dialog>

      <RestoreDialog
        packId={packId}
        path={file.path}
        text={text}
        request={restoring}
        onClose={() => {
          setRestoring(null);
        }}
        onApply={setText}
        scope={() => section.current}
      />

      <ConfirmDialog
        open={dialog === 'reload'}
        onOpenChange={(open) => {
          if (!open) setDialog('none');
        }}
        title={t('conflito.recarregarConfirmarTitulo', { arquivo: name })}
        description={t('conflito.recarregarConfirmarTexto')}
        confirmLabel={t('conflito.recarregarConfirmar')}
        onConfirm={() => {
          reloadFrom(file);
          setFormReset((key) => key + 1);
          setDialog('none');
        }}
      />
      <ConfirmDialog
        open={dialog === 'overwrite'}
        onOpenChange={(open) => {
          if (!open) setDialog('none');
        }}
        title={t('conflito.sobrescreverTitulo', { arquivo: name })}
        description={t('conflito.sobrescreverTexto')}
        confirmLabel={t('conflito.sobrescreverConfirmar')}
        confirmingLabel={t('editor.salvando')}
        onConfirm={async () => {
          const body = await flush();
          if (body === null) setDialog('none');
          else await doWrite(file.hash, body);
        }}
      />
      <ConfirmDialog
        open={dialog === 'discard'}
        onOpenChange={(open) => {
          if (!open) setDialog('none');
        }}
        title={t('descartarDialogo.titulo', { arquivo: name })}
        description={t('descartarDialogo.texto')}
        confirmLabel={t('descartarDialogo.confirmar')}
        onConfirm={() => {
          discard();
          setDialog('none');
        }}
      />
    </section>
  );
}
