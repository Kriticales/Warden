/**
 * Seção Configs do pack (SPEC T12; ADR-0067; esboço aprovado `design/bug-01/configs.html`,
 * opção 1 "Três colunas" com o "Comparar" da opção 3).
 *
 * - **Esquerda**: o título, o seletor **Do pack | Do teste local | Comparar**, uma busca só
 *   (nomes e conteúdo; os resultados ficam no lugar da árvore), os filtros "Mudou do padrão" e
 *   "Diferente do pack" em botões e a árvore em três grupos: No pack, Só no teste e Só neste
 *   computador (`places/`).
 * - **Meio**: o editor (Formulário | Texto) com a faixa do lugar; no teste, cada chave diferente
 *   do pack mostra "no pack: X" e **Trazer para o pack**, e no Texto as linhas diferentes ficam
 *   marcadas. No Comparar, o teste e o pack lado a lado com as setas → e ←.
 * - **Direita**: **Detalhes** (onde está, diferenças com o pack, avisos, Marcar como pessoal),
 *   recolhível pelo botão Detalhes.
 *
 * Por que juntar as origens: os mods criam as configs na instância de teste quando o jogo abre;
 * a seção que lia só o pack mostrava só a config do Crash Assistant.
 *
 * O arquivo, a vista e a linha moram na URL (`arquivo`, `origem`, `linha`). Com alterações não
 * salvas, qualquer saída (outro arquivo, outra seção, uma vista que troca o editor, fechar o app)
 * pede confirmação: Salvar e continuar, Descartar ou Continuar editando. A vista que mostra o
 * mesmo editor (`paneOf`) não pergunta, porque nada se perde. Fechar o app passa por `closing.ts`.
 *
 * Com alterações não salvas, a releitura do disco nunca troca o editor por outra coisa: ele fica
 * com a vista e a origem em que está (`Editing`), mesmo que a lista ou o arquivo não possam
 * ser relidos (uma faixa avisa) ou que o arquivo passe a existir em outro lugar.
 */
import { useBlocker } from '@tanstack/react-router';
import { Lock, Monitor, PanelRight, RotateCcw } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';

import { EmptyState } from '../../components/common/EmptyState';
import { ErrorPanel } from '../../components/common/ErrorPanel';
import { LoadingState } from '../../components/common/LoadingState';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
} from '../../components/ui/alert-dialog';
import { Button } from '../../components/ui/button';
import { showToast } from '../../components/ui/toast';
import type {
  ConfigComparison,
  ConfigContent,
  ConfigOrigin,
  PackId,
  PlacedConfig,
} from '../../lib/ipc/bindings';
import { cn } from '../../lib/cn';
import { usePack } from '../packs/api';
import { useSettings } from '../settings/api';
import { useConfigFile } from './api';
import { useCloseGuard } from './closing';
import type { LineRequest } from './components/CodeEditor';
import { ConfigEditor, type EditorGuard, type EditorPackDiff } from './components/ConfigEditor';
import type { RefusedField } from './form/ConfigForm';
import { ChangedFilter } from './form/defaults/ChangedFilter';
import { baseName } from './model';
import { usePlaceActions, type PlaceActions } from './places/actions';
import { useConfigCompare, useConfigOverview } from './places/api';
import { CompareView } from './places/CompareView';
import { DetailsPanel } from './places/DetailsPanel';
import { EditorBand } from './places/EditorBand';
import { FilterChip } from './places/FilterChip';
import {
  byPath,
  differingCount,
  editorOrigin,
  filterFiles,
  friendlyKey,
  groupFiles,
  hasNoEditor,
  initiallyOpen,
  openPathTo,
  paneOf,
  paramOf,
  viewOf,
  type OriginParam,
  type View,
} from './places/model';
import { PlacesTree } from './places/PlacesTree';
import { useConfigSearch } from './search/api';
import { ConfigSearchField } from './search/ConfigSearchField';
import { ConfigSearchResults } from './search/ConfigSearchResults';
import { useScriptAddon } from './scripts/useScriptAddon';
import './configs.css';

export interface ConfigsSearch {
  /** A vista: `pack`, `instancia` (teste local) ou `comparar`. Sem ela, o teste local quando a
   * instância existe; senão, o pack. */
  origem?: OriginParam;
  /** Caminho do arquivo aberto. */
  arquivo?: string;
  /** Linha para ir no arquivo aberto (resultado da busca em todas as configs). */
  linha?: number;
}

export interface ConfigsPageProps {
  packId: PackId;
  search: ConfigsSearch;
  onNavigate: (search: ConfigsSearch) => void;
}

/** Largura da janela a partir da qual o painel Detalhes abre sozinho. */
const DETAILS_MIN_WIDTH = 1280;

/** O painel Detalhes (o botão do editor o controla). */
const DETAILS_ID = 'cfgx-det';

/** Os detalhes abertos ou fechados valem para a seção toda nesta abertura do app. */
// Aberto de começo só quando cabe ao lado do editor (o esboço aprovado tem 1440 px).
const remembered: { details: boolean | null } = { details: null };

/** O arquivo com alterações não salvas e onde o editor o abriu. */
interface Editing {
  path: string;
  view: View;
  origin: ConfigOrigin;
}

const VIEWS: { view: View; label: 'pack' | 'test' | 'compare' }[] = [
  { view: 'pack', label: 'pack' },
  { view: 'test', label: 'test' },
  { view: 'compare', label: 'compare' },
];

/**
 * As diferenças do arquivo aberto com o outro lado. É o mesmo objeto enquanto elas não mudam: o
 * formulário refaz as linhas diferentes quando ele muda.
 */
function usePackDiff(
  file: PlacedConfig | undefined,
  comparison: ConfigComparison | undefined,
  origin: ConfigOrigin,
  { busy, bring }: PlaceActions,
): EditorPackDiff | null {
  const path = file?.place === 'pack' && file.differs ? file.path : null;
  const latestBring = useRef(bring);
  useEffect(() => {
    latestBring.current = bring;
  });
  return useMemo(() => {
    if (path === null || !comparison) return null;
    const inTest = origin === 'instance';
    if (!comparison.byKey) {
      return inTest ? { keys: new Map(), side: 'test', packText: comparison.packText } : null;
    }
    return {
      keys: new Map(comparison.keys.map((key) => [key.key, key])),
      side: inTest ? 'test' : 'pack',
      packText: comparison.packText,
      busyKey: busy?.startsWith(`${path}|`) ? busy.slice(path.length + 1) : null,
      ...(inTest
        ? {
            onBring: (key: string) => {
              latestBring.current(path, [key]);
            },
          }
        : {}),
    };
  }, [path, comparison, origin, busy]);
}

export function ConfigsPage({ packId, search, onNavigate }: ConfigsPageProps) {
  const { t } = useTranslation('configs');
  const pack = usePack(packId);
  const settings = useSettings();
  const overview = useConfigOverview(packId);
  const testAvailable = overview.data?.testAvailable ?? false;
  const path = search.arquivo ?? null;
  const placed = byPath(overview.data?.files, path);
  // Com alterações não salvas, a vista e a origem só mudam por escolha da pessoa (que passa pela
  // guarda de saída), nunca porque a releitura achou o arquivo em outro lugar.
  const [editing, setEditing] = useState<Editing | null>(null);
  const dirty = editing !== null;
  const held =
    editing !== null && editing.path === path
      ? {
          origin: editing.origin,
          view: search.origem ? viewOf(search.origem, testAvailable) : editing.view,
        }
      : null;
  const view = held?.view ?? viewOf(search.origem, testAvailable, search.arquivo !== undefined);
  const origin: ConfigOrigin = held?.origin ?? editorOrigin(view, placed);
  // Sem de onde ler, a tela só explica. O texto não salvo, se houver, continua na tela.
  const noEditor = held === null && hasNoEditor(placed);
  const file = useConfigFile(packId, origin, noEditor ? null : path);
  const compareWanted = placed?.place === 'pack' && placed.inTest && placed.differs;
  const comparison = useConfigCompare(packId, path, compareWanted);
  // Desligada, a consulta ainda guarda as diferenças da última vez, que podem já não existir.
  const differences = compareWanted ? comparison.data : undefined;
  const go = (next: View, nextPath: string | null = path, line?: number) => {
    onNavigate({
      origem: paramOf(next),
      ...(nextPath === null ? {} : { arquivo: nextPath }),
      ...(line === undefined ? {} : { linha: line }),
    });
  };
  const actions = usePlaceActions(packId, {
    testAvailable,
    onLeftPack: (left, inTest) => {
      // A árvore age em qualquer arquivo; só o aberto muda a tela. O editor que lia do pack ficou
      // sem arquivo; o que lê do teste continua como está.
      if (origin !== 'pack' || !left.some((file) => file.path === path)) return;
      go(inTest ? 'test' : view, inTest ? path : null);
    },
    onUnmarked: (file) => {
      // O pack não tem o arquivo: ele agora é uma config comum do teste local. O que só a lista do
      // pack mostra voltou para ele, e a vista serve.
      if (view === 'pack' && !file.inPack && !file.packOnly) go('test');
    },
  });
  const [searchText, setSearchText] = useState('');
  const [resultsOpen, setResultsOpen] = useState(false);
  const [onlyChanged, setOnlyChanged] = useState(false);
  const [onlyDiffers, setOnlyDiffers] = useState(false);
  // As pastas abertas ficam aqui, não na árvore: ela é refeita quando a vista muda, e a vista
  // muda sozinha quando a releitura descobre que o pack já tem um teste local.
  const [openDirs, setOpenDirs] = useState(() => initiallyOpen(path));
  // Abrir um arquivo (pela busca, por um link, pela URL) ou ele mudar de grupo abre uma vez as
  // pastas que levam a ele; depois, fechar é escolha da pessoa.
  const place = placed?.place;
  const [revealed, setRevealed] = useState({ path, place });
  if (revealed.path !== path || revealed.place !== place) {
    setRevealed({ path, place });
    if (path !== null && (place !== undefined || revealed.path !== path)) {
      setOpenDirs(openPathTo(openDirs, path, place));
    }
  }
  const [showDetails, setShowDetails] = useState(
    () => remembered.details ?? window.innerWidth >= DETAILS_MIN_WIDTH,
  );
  // Cada linha que chega pela URL é um pedido novo. O número muda junto com ela, e não no clique:
  // a URL só muda depois, e o editor atenderia o pedido novo com a linha antiga.
  const [asked, setAsked] = useState({ path, line: search.linha, request: 0 });
  if (asked.path !== path || asked.line !== search.linha) {
    setAsked({ path, line: search.linha, request: asked.request + 1 });
  }
  const searching = resultsOpen && searchText.trim() !== '';
  const searchOrigin: ConfigOrigin = view === 'pack' || !testAvailable ? 'pack' : 'instance';
  const goTo: LineRequest | null =
    asked.line === undefined ? null : { line: asked.line, request: asked.request };

  // "Mudou do padrão": os arquivos com alguma chave diferente do padrão (pelo índice da busca).
  // `null` enquanto não se sabe (sem resposta ou com erro): nunca "nenhum mudou".
  const changed = useConfigSearch(packId, searchOrigin, '', null, true, true);
  const changedGroups = changed.isError ? undefined : changed.data?.results?.groups;
  const changedPaths = useMemo(
    () => (changedGroups ? new Set(changedGroups.map((group) => group.path)) : null),
    [changedGroups],
  );

  // As alterações não salvas do editor aberto; a referência é para a guarda ler o valor atual.
  const guard = useRef<EditorGuard | null>(null);
  // Onde está o editor que está na tela, para a guarda saber o que manter.
  const shown = useRef<Editing | null>(null);
  useEffect(() => {
    shown.current = path === null ? null : { path, view, origin };
  }, [path, view, origin]);
  const onGuard = useCallback(
    (next: EditorGuard | null) => {
      guard.current = next;
      setEditing(next?.dirty ? shown.current : null);
    },
    [setEditing],
  );

  // Sem `origem` na URL vale a vista calculada: escolher outra linha do mesmo arquivo não é
  // trocar de vista.
  const originOf = (value: unknown) => (value as ConfigsSearch).origem ?? paramOf(view);
  // A vista pedida mostra este mesmo editor, com o que foi digitado. Na dúvida, não.
  const keepsEditor = (next: unknown) => {
    const { origem } = next as ConfigsSearch;
    return (
      origem !== undefined &&
      paneOf(viewOf(origem, testAvailable), placed, testAvailable) === origin
    );
  };
  const blocker = useBlocker({
    // Ir para outra linha do mesmo arquivo, ou para outra vista do mesmo editor, não sai dele.
    shouldBlockFn: ({ current, next }) =>
      (guard.current?.dirty ?? false) &&
      !(
        current.pathname === next.pathname &&
        (current.search as ConfigsSearch).arquivo === (next.search as ConfigsSearch).arquivo &&
        (originOf(current.search) === originOf(next.search) || keepsEditor(next.search))
      ),
    enableBeforeUnload: () => guard.current?.dirty ?? false,
    withResolver: true,
  });

  // Fechar o app com alterações não salvas: a mesma pergunta, e a janela só fecha depois dela.
  const [closing, setClosing] = useState(false);
  // Enquanto grava, a pergunta fica aberta e ocupada: ninguém digita no meio (o que viesse depois
  // do texto enviado se perderia), e outro pedido de sair não conta.
  const [savingToLeave, setSavingToLeave] = useState(false);
  const closeWindow = useCloseGuard(dirty, () => {
    if (!savingToLeave) setClosing(true);
  });
  const stay = () => {
    setClosing(false);
    blocker.reset?.();
  };
  // A saída que a pergunta segura pode mudar durante a gravação (o botão Voltar do mouse).
  const latestStay = useRef(stay);
  useEffect(() => {
    latestStay.current = stay;
  });
  const discardAndLeave = () => {
    // O editor pode continuar na tela (a pessoa desiste de fechar com o jogo aberto, por exemplo).
    // O descarte vale antes de seguir.
    guard.current?.discard();
    if (!closing) {
      blocker.proceed?.();
      return;
    }
    stay();
    void closeWindow();
  };
  // O campo recusado por "Salvar e continuar" ou "Salvar e fechar": o foco vai para ele quando a
  // pergunta fecha (antes disso, ela prende o foco).
  const refusedField = useRef<RefusedField | null>(null);
  const saveAndLeave = async () => {
    refusedField.current = null;
    setSavingToLeave(true);
    let saved: boolean;
    try {
      saved =
        (await guard.current?.save((field) => {
          refusedField.current = field;
          showToast({ kind: 'warn', title: t('sair.valorRecusado', { campo: field.name }) });
        })) ?? true;
    } finally {
      setSavingToLeave(false);
    }
    if (saved && !closing) {
      blocker.proceed?.();
      return;
    }
    // A pergunta sai da frente: do erro da gravação, no editor, ou da pergunta do jogo aberto.
    latestStay.current();
    if (saved) await closeWindow();
  };

  const files = overview.data?.files ?? [];
  const filtered = filterFiles(files, {
    changed: onlyChanged ? changedPaths : null,
    differs: onlyDiffers && view !== 'pack',
  });
  const groups = groupFiles(filtered, view, testAvailable);
  const onlyTestCount = files.filter((entry) => entry.place === 'test').length;
  const changedCount = changedPaths
    ? files.filter((entry) => changedPaths.has(entry.path)).length
    : null;
  // Os mesmos filtros valem para os resultados da busca (SPEC T12).
  const differingPaths =
    onlyDiffers && view !== 'pack'
      ? new Set(files.filter((entry) => entry.differs).map((entry) => entry.path))
      : null;
  const filtering = onlyChanged || (onlyDiffers && view !== 'pack');

  const select = (nextPath: string, line?: number) => {
    go(view, nextPath, line);
  };
  const clearSearch = () => {
    setSearchText('');
    setResultsOpen(false);
  };
  const toggleDetails = () => {
    remembered.details = !showDetails;
    setShowDetails(!showDetails);
  };

  // Scripts KubeJS e CraftTweaker abrem com os recursos do editor de scripts (C-07; T26).
  const onOpenFile = (next: string) => {
    onNavigate({ origem: paramOf(view), arquivo: next });
  };
  const onOpenInInstance = (next: string) => {
    onNavigate({ origem: 'instancia', arquivo: next });
  };
  const scriptAddon = useScriptAddon({
    packId,
    origin,
    path,
    loader: pack.data?.loader ?? null,
    minecraft: pack.data?.minecraft ?? null,
    onOpenFile,
    onOpenInInstance,
  });

  const onViewKey = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const index = VIEWS.findIndex((entry) => entry.view === view);
    const step = event.key === 'ArrowRight' ? 1 : -1;
    const next = VIEWS[(index + step + VIEWS.length) % VIEWS.length];
    if (!next) return;
    go(next.view);
    const group = event.currentTarget.parentElement;
    requestAnimationFrame(() => {
      group?.querySelector<HTMLButtonElement>(`[data-view="${next.view}"]`)?.focus();
    });
  };

  const perKeys = (differences?.keys ?? []).filter((key) => key.perKey).map((key) => key.key);
  const packDiff = usePackDiff(placed, differences, origin, actions);

  const detailsButton = placed ? (
    <Button
      size="sm"
      icon={PanelRight}
      aria-expanded={showDetails}
      aria-controls={DETAILS_ID}
      className={cn('cfgx__det-toggle', showDetails && 'is-on')}
      onClick={toggleDetails}
    >
      {t('detalhes.botao')}
    </Button>
  ) : null;

  const friendly = placed?.place === 'personal' ? friendlyKey(placed.path) : null;
  const compareMode = paneOf(view, placed, testAvailable) === 'sideBySide';
  // `compareMode` já garante o arquivo; o TypeScript não acompanha.
  const compared = compareMode ? placed : undefined;

  // Só com alterações não salvas: a releitura falhou, mas o que foi digitado continua no editor.
  const rereadError = !held
    ? null
    : file.isError
      ? { title: t('releitura.arquivo'), error: file.error }
      : overview.isError
        ? { title: t('releitura.lista'), error: overview.error }
        : null;

  const editorOf = (content: ConfigContent) => (
    <ConfigEditor
      key={`${origin}:${content.path}`}
      packId={packId}
      origin={origin}
      file={content}
      loader={pack.data?.loader ?? null}
      minecraft={pack.data?.minecraft ?? null}
      showDiff={settings.data?.configDiffBeforeSave ?? true}
      onGuard={onGuard}
      goTo={goTo}
      addon={scriptAddon}
      headActions={detailsButton}
      title={friendly ? t(`pessoal.nomes.${friendly}`) : undefined}
      packDiff={packDiff}
      band={
        <>
          {rereadError ? (
            <div className="cfg-editor__notice">
              <ErrorPanel
                compact
                title={rereadError.title}
                error={rereadError.error}
                onRetry={() => {
                  void overview.refetch();
                  void file.refetch();
                }}
              />
            </div>
          ) : null}
          {view === 'compare' && placed && placed.place !== 'pack' ? (
            <div className="band band--own" role="note">
              <span className="band__t">{t('comparar.soVale')}</span>
            </div>
          ) : null}
          {placed ? (
            <EditorBand
              file={placed}
              view={view}
              testAvailable={testAvailable}
              perKeys={perKeys}
              dirty={dirty}
              actions={actions}
              onShowTest={() => {
                go('test');
              }}
            />
          ) : null}
        </>
      }
    />
  );

  let main;
  if (held && file.data) {
    main = editorOf(file.data);
  } else if (overview.isPending) {
    main = <LoadingState label={t('carregando')} />;
  } else if (overview.isError) {
    main = (
      <ErrorPanel
        title={t('erroArvore')}
        error={overview.error}
        onRetry={() => {
          void overview.refetch();
        }}
      />
    );
  } else if (noEditor && placed) {
    main = (
      <EmptyState
        compact
        glyph="box"
        title={t('vazio.guardadaTitulo', { arquivo: baseName(placed.path) })}
        text={placed.packOnly ? t('vazio.guardadaTextoPack') : t('vazio.guardadaTexto')}
        actions={
          <Button
            size="sm"
            icon={Lock}
            onClick={() => {
              actions.unmarkPersonal(placed);
            }}
          >
            {t('pessoal.desmarcar')}
          </Button>
        }
      />
    );
  } else if (view !== 'pack' && !testAvailable) {
    main = (
      <EmptyState
        glyph="dots"
        title={t('vazio.instanciaTitulo')}
        text={t('vazio.instanciaTexto')}
      />
    );
  } else if (files.length === 0) {
    main = <EmptyState glyph="dots" title={t('vazio.titulo')} text={t('vazio.texto')} />;
  } else if (path === null) {
    main = (
      <EmptyState
        compact
        glyph="box"
        title={t('vazio.semArquivoTitulo')}
        text={t('vazio.semArquivoTexto')}
      />
    );
  } else if (compared) {
    main =
      compared.differs && comparison.isError ? (
        <ErrorPanel title={t('editor.erroArquivo', { arquivo: path })} error={comparison.error} />
      ) : compared.differs && !differences ? (
        <LoadingState label={t('editor.carregandoArquivo')} />
      ) : (
        <div className="cfgx__compare">
          <div className="editor__bar cfg-edhead">
            <span className="cfg-edhead__t">
              <span className="cfg-edhead__name">{compared.path.split('/').pop()}</span>
              <span className="cfg-edhead__path">
                <span className="editor__file">{compared.path}</span>
              </span>
            </span>
            {detailsButton}
          </div>
          {differences ? (
            <CompareView file={compared} comparison={differences} actions={actions} />
          ) : (
            <div className="cmp">
              <div className="cmp__sum">
                <span className="cmp__sum-t">
                  <b>{t('comparar.igual')}</b> {t('comparar.igualTexto')}
                </span>
              </div>
            </div>
          )}
        </div>
      );
  } else if (view === 'pack' && placed?.place === 'personal' && !placed.inPack) {
    main = (
      <EmptyState
        compact
        glyph="box"
        title={t('vazio.pessoalTitulo', { arquivo: baseName(placed.path) })}
        text={t('vazio.pessoalTexto')}
        actions={
          <Button
            size="sm"
            icon={Monitor}
            onClick={() => {
              go('test');
            }}
          >
            {t('grupos.verNoTeste')}
          </Button>
        }
      />
    );
  } else if (file.isPending) {
    main = <LoadingState label={t('editor.carregandoArquivo')} />;
  } else if (file.isError) {
    main = (
      <ErrorPanel
        title={t('editor.erroArquivo', { arquivo: path })}
        error={file.error}
        onRetry={() => {
          void file.refetch();
        }}
      />
    );
  } else {
    main = editorOf(file.data);
  }

  return (
    <div className={cn('cfgx', showDetails && placed ? 'cfgx--det' : '')}>
      <aside className="cfgx__nav" aria-labelledby="cfgx-title">
        <div className="cfgx__colhead">
          <h1 id="cfgx-title">{t('titulo')}</h1>
          <Button
            size="sm"
            variant="ghost"
            iconOnly
            icon={RotateCcw}
            onClick={() => {
              void overview.refetch();
              void file.refetch();
            }}
          >
            {t('recarregar')}
          </Button>
        </div>
        <div className="cfgx__top">
          <div className="cfgx__origin">
            <div
              className="segmented segmented--wide"
              role="radiogroup"
              aria-label={t('origem.rotulo')}
            >
              {VIEWS.map((entry) => {
                const disabled = entry.view !== 'pack' && !testAvailable && overview.isSuccess;
                return (
                  <button
                    key={entry.view}
                    type="button"
                    role="radio"
                    data-view={entry.view}
                    aria-checked={view === entry.view}
                    aria-disabled={disabled ? true : undefined}
                    title={disabled ? t('origem.semTeste') : undefined}
                    tabIndex={view === entry.view ? 0 : -1}
                    onKeyDown={onViewKey}
                    onClick={() => {
                      if (!disabled) go(entry.view);
                    }}
                  >
                    <span>{t(`origem.${entry.label}`)}</span>
                  </button>
                );
              })}
            </div>
            <p className={cn('cfgx__cap', `cfgx__cap--${view}`)}>
              {view === 'pack' ? (
                <>
                  <b>{t('origem.legendaPack')}</b> {t('origem.legendaPackTexto')}
                </>
              ) : view === 'test' ? (
                <>
                  <b>{t('origem.legendaTeste')}</b> {t('origem.legendaTesteTexto')}
                </>
              ) : (
                <>
                  <b>{t('origem.legendaComparar')}</b> {t('origem.legendaCompararTexto')}
                </>
              )}
            </p>
          </div>
          <ConfigSearchField
            packId={packId}
            origin={searchOrigin}
            value={searchText}
            onChange={(value) => {
              setSearchText(value);
              setResultsOpen(true);
            }}
            onFocus={() => {
              setResultsOpen(true);
            }}
            onClear={clearSearch}
          />
          <div className="fchips fchips--stack" role="group" aria-label={t('filtros.rotulo')}>
            <ChangedFilter
              long
              checked={onlyChanged}
              onChange={setOnlyChanged}
              count={changedCount}
            />
            {view === 'pack' ? null : (
              <FilterChip
                label={t('filtros.difere')}
                place="test"
                pressed={onlyDiffers}
                count={differingCount(files)}
                title={t('filtros.difereDica')}
                onChange={setOnlyDiffers}
              />
            )}
          </div>
        </div>
        <div className="cfgx__list">
          {searching ? (
            <ConfigSearchResults
              packId={packId}
              origin={searchOrigin}
              query={searchText}
              onlyChanged={onlyChanged}
              onlyPaths={differingPaths}
              onOpen={(nextPath, line) => {
                setResultsOpen(false);
                // O resultado que já está na URL: ela não muda, então o pedido novo nasce aqui.
                if (nextPath === path && line === search.linha) {
                  setAsked({ path, line, request: asked.request + 1 });
                }
                // O arquivo já aberto não muda o caminho, e a pasta dele pode estar fechada.
                if (nextPath === path) setOpenDirs(openPathTo(openDirs, path, place));
                select(nextPath, line);
              }}
              onClear={clearSearch}
            />
          ) : overview.isSuccess ? (
            <>
              {overview.data.truncated ? (
                <p className="ctree__note">{t('arvore.cortada', { max: '20.000' })}</p>
              ) : null}
              {onlyChanged && changedPaths === null ? (
                changed.isError ? (
                  <ErrorPanel
                    compact
                    title={t('filtros.mudouErro')}
                    error={changed.error}
                    onRetry={() => {
                      void changed.refetch();
                    }}
                  />
                ) : (
                  <LoadingState label={t('carregando')} />
                )
              ) : filtering && filtered.length === 0 ? (
                <p className="ctree__note">{t('filtros.nenhum')}</p>
              ) : (
                <PlacesTree
                  key={view}
                  groups={groups}
                  view={view}
                  selected={path}
                  dirty={dirty ? path : null}
                  open={openDirs}
                  onOpenChange={setOpenDirs}
                  expandAll={filtering}
                  onlyTestCount={onlyTestCount}
                  actions={actions}
                  onSelect={select}
                  onShowTest={() => {
                    go('test', null);
                  }}
                />
              )}
            </>
          ) : null}
        </div>
        {view === 'pack' ? <p className="cfgx__foot">{t('grupos.rodapePack')}</p> : null}
      </aside>

      <div className="cfgx__main">{main}</div>

      {showDetails && placed ? (
        <div id={DETAILS_ID} className="cfgx__det-wrap">
          <DetailsPanel
            file={placed}
            view={view}
            comparison={differences}
            testAvailable={testAvailable}
            dirty={dirty}
            actions={actions}
          />
        </div>
      ) : null}

      {actions.dialogs}

      <AlertDialog
        open={closing || blocker.status === 'blocked'}
        onOpenChange={(open) => {
          if (!open && !savingToLeave) stay();
        }}
      >
        <AlertDialogContent
          title={t('sair.titulo')}
          description={t('sair.texto', { arquivo: path ?? '' })}
          focusOnClose={() => {
            const field = refusedField.current;
            refusedField.current = null;
            return field?.input() ?? null;
          }}
          footer={
            <>
              <AlertDialogCancel asChild>
                <Button variant="ghost" disabled={savingToLeave}>
                  {t('sair.ficar')}
                </Button>
              </AlertDialogCancel>
              <Button variant="danger" disabled={savingToLeave} onClick={discardAndLeave}>
                {t('sair.descartar')}
              </Button>
              <Button
                variant="primary"
                loading={savingToLeave}
                onClick={() => {
                  void saveAndLeave();
                }}
              >
                {savingToLeave
                  ? t('editor.salvando')
                  : closing
                    ? t('sair.salvarFechar')
                    : t('sair.salvar')}
              </Button>
            </>
          }
        />
      </AlertDialog>
    </div>
  );
}
