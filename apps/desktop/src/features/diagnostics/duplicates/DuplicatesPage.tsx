/**
 * Página "Itens repetidos entre mods" (SPEC T32; protótipo aprovado `repetidos`): os materiais
 * que mais de um mod adiciona, como o Warden sabe disso e o mod que junta os repetidos nesta
 * versão. É um conselho: não usa as cores nem as palavras de erro e de aviso, e nada daqui barra
 * o teste ou a publicação.
 */
import { Link } from '@tanstack/react-router';
import {
  ArrowLeft,
  FileCode,
  Info,
  Merge,
  Play,
  Plus,
  RefreshCw,
  TriangleAlert,
} from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { Trans, useTranslation } from 'react-i18next';

import { PageHead } from '../../../app/layout/PageHead';
import { progressPercent } from '../../../app/tasks/operation-text';
import { EmptyState } from '../../../components/common/EmptyState';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { LoadingState } from '../../../components/common/LoadingState';
import { ProgressBar } from '../../../components/common/ProgressBar';
import { Alert } from '../../../components/ui/alert';
import { Button } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { showToast } from '../../../components/ui/toast';
import type {
  DuplicatesView,
  PackId,
  UnifierSolution,
  UnifierRef,
} from '../../../lib/ipc/bindings';
import { DependenciesDialog } from '../../add/dependencies/DependenciesDialog';
import { usePack } from '../../packs/api';
import { loaderName } from '../../packs/lib/pack-list';
import { useGame, useTestStore } from '../../test/store';
import { useOpenTest } from '../../test/TestButton';
import { useDuplicates, useRunDuplicates, useRunningRead } from './api';
import './duplicates.css';
import { MaterialCard } from './MaterialCard';
import { whenText } from './text';

export function DuplicatesPage({ packId }: { packId: PackId }) {
  const { t } = useTranslation('itensRepetidos');
  const duplicates = useDuplicates(packId);
  const run = useRunDuplicates(packId);
  const running = useRunningRead(packId);
  const checking = run.isPending || running !== null;
  const verify = () => {
    run.mutate(undefined);
  };

  const view = duplicates.data;
  let content: ReactNode;
  if (checking) {
    content = <Reading progress={running?.progress ?? null} />;
  } else if (duplicates.isPending) {
    content = <LoadingState label={t('lendo')} />;
  } else if (duplicates.isError) {
    content = (
      <ErrorPanel
        title={t('erroLer')}
        error={duplicates.error}
        onRetry={() => {
          void duplicates.refetch();
        }}
      />
    );
  } else if (!view) {
    content = <NeverChecked packId={packId} onVerify={verify} />;
  } else {
    content = <Checked packId={packId} view={view} onVerify={verify} />;
  }

  return (
    <div className="stack dups-page">
      <PageHead
        title={t('titulo')}
        sub={t('descricao')}
        back={
          <Button asChild variant="ghost" size="sm">
            {/* `exact`: sem isso, o link se anunciaria como a página atual, que é filha dele. */}
            <Link to="/packs/$packId/problemas" params={{ packId }} activeOptions={{ exact: true }}>
              <Icon icon={ArrowLeft} />
              {t('voltar')}
            </Link>
          </Button>
        }
      />
      {run.isError ? (
        <ErrorPanel title={t('erroVerificar')} error={run.error} compact onRetry={verify} />
      ) : null}
      {content}
    </div>
  );
}

/** A linha com a origem da leitura e o botão, acima do conteúdo. */
function MetaRow({ children, action }: { children: ReactNode; action: ReactNode }) {
  return (
    <div className="dups-meta">
      <span className="dups-meta__txt">{children}</span>
      {action}
    </div>
  );
}

function Why() {
  const { t } = useTranslation('itensRepetidos');
  return <p className="dups-why">{t('porQue')}</p>;
}

function Reading({ progress }: { progress: Parameters<typeof progressPercent>[0] }) {
  const { t } = useTranslation('itensRepetidos');
  const total = progress?.total;
  return (
    <div aria-busy="true">
      <MetaRow
        action={
          <Button size="sm" loading>
            {t('verificando')}
          </Button>
        }
      >
        {t('lendo')}
      </MetaRow>
      <div className="panel dups-narrow">
        <ProgressBar
          value={progressPercent(progress)}
          label={total ? t('lendoTags', { count: total }) : t('lendo')}
          meta={t('lendoNota')}
        />
      </div>
    </div>
  );
}

function NeverChecked({ packId, onVerify }: { packId: PackId; onVerify: () => void }) {
  const { t } = useTranslation('itensRepetidos');
  const game = useGame();
  const start = useTestStore((store) => store.start);
  const openTest = useOpenTest();
  return (
    <>
      <Why />
      <EmptyState
        glyph="search"
        title={t('semDados.titulo')}
        text={t('semDados.texto')}
        actions={
          <>
            <Button variant="primary" icon={RefreshCw} onClick={onVerify}>
              {t('verificarAgora')}
            </Button>
            <Button
              icon={Play}
              disabled={game !== null}
              onClick={() => {
                void start(packId);
                openTest(packId);
              }}
            >
              {t('testar')}
            </Button>
          </>
        }
      />
    </>
  );
}

function Checked({
  packId,
  view,
  onVerify,
}: {
  packId: PackId;
  view: DuplicatesView;
  onVerify: () => void;
}) {
  const { t } = useTranslation('itensRepetidos');
  const pack = usePack(packId);
  const listId = useId();
  const [adding, setAdding] = useState<UnifierRef | null>(null);
  const { report } = view;
  const { solution, materials } = report;
  const meta = (
    <MetaRow
      action={
        <Button size="sm" icon={RefreshCw} onClick={onVerify}>
          {t('verificarAgora')}
        </Button>
      }
    >
      {t(`lido.${view.origin}`, { quando: whenText(t, view.checkedAtMs) })}
    </MetaRow>
  );
  if (materials.length === 0) {
    return (
      <>
        {meta}
        <EmptyState
          kind="ok"
          glyph="check"
          title={t('vazio.titulo')}
          text={t('vazio.texto', { count: report.mods })}
        />
      </>
    );
  }
  const unified = materials.filter((material) => material.unified).length;
  return (
    <>
      {meta}
      <div className="stack-3">
        {report.approximate ? (
          <Alert kind="warn" title={t('aproximada.titulo', { minecraft: report.minecraft })}>
            {t('aproximada.texto')}
          </Alert>
        ) : null}
        <Why />
        <SolutionPanel
          packId={packId}
          solution={solution}
          target={`${loaderName(view.loader ?? '')} ${report.minecraft}`.trim()}
          unified={unified}
          onAdd={setAdding}
        />
      </div>
      <section aria-labelledby={listId}>
        <h2 className="group-title" id={listId}>
          {t('lista')} <span className="t-3">{materials.length}</span>
        </h2>
        <ul className="dups">
          {materials.map((material, index) => (
            <MaterialCard
              key={material.id}
              material={material}
              report={report}
              open={index === 0 && solution.type !== 'installed' && !report.approximate}
              onAdd={setAdding}
            />
          ))}
        </ul>
      </section>
      <DependenciesDialog
        packId={packId}
        request={
          adding
            ? {
                choices: [{ source: 'modrinth', projectId: adding.modrinthId }],
                titles: [adding.name],
              }
            : null
        }
        target={{ minecraft: pack.data?.minecraft ?? '', loader: pack.data?.loader ?? null }}
        onClose={() => {
          setAdding(null);
        }}
        onAdded={() => {
          if (adding) {
            showToast({ kind: 'ok', title: t('solucao.adicionado', { nome: adding.name }) });
          }
          setAdding(null);
        }}
      />
    </>
  );
}

/** O mod que junta os repetidos nesta versão, ou o que já está no pack. */
function SolutionPanel({
  packId,
  solution,
  target,
  unified,
  onAdd,
}: {
  packId: PackId;
  solution: UnifierSolution;
  /** "Forge 1.20.1". */
  target: string;
  /** Quantos dos materiais da lista o unificador do pack junta. */
  unified: number;
  onAdd: (unifier: UnifierRef) => void;
}) {
  const { t } = useTranslation('itensRepetidos');
  const titleId = useId();
  // Sem unificador para a versão: o quadro ainda não tem desenho aprovado (SPEC T32).
  if (solution.type === 'none') return null;
  const { unifier } = solution;
  if (solution.type === 'installed') {
    return (
      <Alert
        kind="ok"
        icon={Merge}
        title={
          solution.version
            ? t('instalado.titulo', { nome: unifier.name, versao: solution.version })
            : t('instalado.tituloSemVersao', { nome: unifier.name })
        }
        actions={
          <Button asChild size="sm">
            <Link
              to="/packs/$packId/configs"
              params={{ packId }}
              search={solution.configFile ? { arquivo: solution.configFile } : {}}
            >
              <Icon icon={FileCode} />
              {t('instalado.abrirConfig')}
            </Link>
          </Button>
        }
      >
        {[
          unified > 0 ? t('instalado.fazPara', { count: unified }) : t('instalado.faz'),
          t('instalado.config', { pasta: solution.configDir }),
          ...(solution.ore === 'unsupported' ? [t('instalado.semMinerio')] : []),
        ].join(' ')}
      </Alert>
    );
  }
  return (
    <section className="panel dups-solution" aria-labelledby={titleId}>
      <h2 className="panel__title panel__title--sans" id={titleId}>
        {t('solucao.titulo', { alvo: target })}
      </h2>
      <p className="t-sm t-2">
        <Trans
          t={t}
          i18nKey={unifier.id === 'unidict' ? 'solucao.unidict' : 'solucao.almostunified'}
          components={{ b: <b /> }}
        />
      </p>
      {unifier.outdatedSince !== null ? (
        <p className="t-sm t-warn dups-caveat">
          <Icon icon={TriangleAlert} size="sm" />
          <span>{t('solucao.parado', { ano: unifier.outdatedSince })}</span>
        </p>
      ) : solution.ore === 'unsupported' ? (
        <p className="t-sm t-2 dups-caveat">
          <Icon icon={Info} size="sm" />
          <span>{t('solucao.semMinerio')}</span>
        </p>
      ) : null}
      <div className="row row--wrap">
        <Button
          size="sm"
          variant="primary"
          icon={Plus}
          onClick={() => {
            onAdd(unifier);
          }}
        >
          {t('solucao.adicionar', { nome: unifier.name })}
        </Button>
      </div>
    </section>
  );
}
