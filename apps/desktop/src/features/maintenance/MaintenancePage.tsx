/**
 * Página "Manutenção dos mods" (SPEC T29; protótipo aprovado "manutencao"): os mods com problema,
 * agrupados do mais grave para o menos, os que ficaram sem verificar e, recolhidos, os que ainda
 * não têm versão para o Minecraft mais novo.
 */
import { Link } from '@tanstack/react-router';
import { useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, RefreshCw, Settings } from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { PageHead } from '../../app/layout/PageHead';
import { EmptyState } from '../../components/common/EmptyState';
import { ErrorPanel } from '../../components/common/ErrorPanel';
import { ProgressBar } from '../../components/common/ProgressBar';
import { Alert } from '../../components/ui/alert';
import { Button, buttonVariants } from '../../components/ui/button';
import { Icon } from '../../components/ui/icon';
import { showToast } from '../../components/ui/toast';
import type {
  InventoryItem,
  MaintenanceItem,
  MaintenanceReport,
  PackId,
} from '../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../lib/ipc/errors';
import { useIgnoreFinding } from '../diagnostics/api';
import { useInventory } from '../pack-editor/api';
import { RemoveDialog } from '../pack-editor/mods/RemoveDialog';
import { useAutoCheckUpdates, useUpdatesReport } from '../updates/api';
import { reportItem } from '../updates/model';
import { ReviewDialog } from '../updates/ReviewDialog';
import { maintenanceKeys, useMaintenance, useVerifyMaintenance } from './api';
import { MaintenanceRow, type MaintenanceRowProps, type Unchecked } from './MaintenanceRow';
import { MaintenanceTag } from './MaintenanceTag';
import {
  checkedAt,
  GROUPS,
  hasPlatform,
  inGroup,
  isIgnored,
  PLATFORMS,
  platformOf,
  problemOf,
  situationOf,
  uncheckedItems,
  type Group,
  type Platform,
} from './model';
import { useWhen } from './when';
import './maintenance.css';

export function MaintenancePage({ packId }: { packId: PackId }) {
  const { t } = useTranslation('manutencao');
  const inventory = useInventory(packId);
  const maintenance = useMaintenance(packId);
  const verify = useVerifyMaintenance(packId);
  // Depois de um "Verificar agora", a linha de cima deixa de dizer "ao abrir o pack".
  const manual = verify.isSuccess;
  const run = () => {
    verify.mutate(undefined);
  };

  const head = (
    <PageHead
      title={t('titulo')}
      sub={t('descricao')}
      back={
        <Link
          to="/packs/$packId/problemas"
          params={{ packId }}
          className={buttonVariants({ variant: 'ghost', size: 'sm' })}
        >
          <Icon icon={ArrowLeft} />
          <span>{t('voltar')}</span>
        </Link>
      }
    />
  );

  const error = maintenance.error ?? inventory.error;
  if (error && !maintenance.data) {
    return (
      <div className="stack mtn-page">
        {head}
        <ErrorPanel
          error={error}
          onRetry={() => {
            void inventory.refetch();
            void maintenance.refetch();
          }}
        />
      </div>
    );
  }

  if (!inventory.data || !maintenance.data || verify.isPending) {
    return (
      <div className="stack mtn-page">
        {head}
        <Checking items={inventory.data?.items ?? []} />
      </div>
    );
  }

  return (
    <div className="stack mtn-page">
      {head}
      {verify.isError ? <ErrorPanel compact error={verify.error} onRetry={run} /> : null}
      <Report
        packId={packId}
        report={maintenance.data}
        items={inventory.data.items}
        manual={manual}
        onVerify={run}
      />
    </div>
  );
}

/** Nomes das plataformas, com "e" entre eles. */
function usePlatformNames() {
  const { t } = useTranslation('manutencao');
  return {
    plain: (platforms: readonly Platform[]) =>
      platforms.map((platform) => t(`fontes.${platform}`)).join(t('fontes.e')),
    withArticle: (platforms: readonly Platform[]) =>
      platforms
        .map((platform) => t(platform === 'modrinth' ? 'fontes.oModrinth' : 'fontes.aCurseforge'))
        .join(t('fontes.e')),
  };
}

/** O estado "verificando": o que está sendo consultado e sobre quantos mods. */
function Checking({ items }: { items: readonly InventoryItem[] }) {
  const { t } = useTranslation('manutencao');
  const names = usePlatformNames();
  const asked = items.filter(
    (item) =>
      item.kind === 'mod' &&
      item.state === 'ok' &&
      (item.source === 'modrinth' || item.source === 'curseforge'),
  );
  const platforms = PLATFORMS.filter((platform) => asked.some((item) => item.source === platform));
  if (platforms.length === 0) {
    return <ProgressBar value={null} label={t('verificando')} />;
  }
  return (
    <>
      <div className="mtn-meta">
        <span className="mtn-meta__text">
          {t('meta.verificando', { fontes: names.plain(platforms) })}
        </span>
        <Button size="sm" loading disabled>
          {t('verificando')}
        </Button>
      </div>
      <div className="panel mtn-narrow">
        <ProgressBar
          value={null}
          label={t('carregando.titulo', {
            count: asked.length,
            fontes: names.withArticle(platforms),
          })}
          meta={t('carregando.texto')}
        />
      </div>
    </>
  );
}

/** "Verificado ao abrir o pack, hoje, às 14:02 · Modrinth e CurseForge", ou um por um. */
function useMetaLine(report: MaintenanceReport, manual: boolean): string {
  const { t } = useTranslation('manutencao');
  const names = usePlatformNames();
  const when = useWhen();
  const platforms = PLATFORMS.filter((platform) => hasPlatform(report, platform));
  const times = platforms.map((platform) => checkedAt(report, platform));
  const together =
    platforms.every((platform) => problemOf(report, platform) === null) &&
    times.every((time) => time !== null);
  const texts = times.flatMap((time) => (time === null ? [] : [when(time)]));
  const [first] = texts;
  if (together && first !== undefined && texts.every((text) => text === first)) {
    return t(manual ? 'meta.manual' : 'meta.aoAbrir', {
      quando: first,
      fontes: names.plain(platforms),
    });
  }
  return platforms
    .map((platform) => {
      if (problemOf(report, platform)?.kind === 'missingKey') return t('meta.semChave');
      const fonte = t(`fontes.${platform}`);
      const time = checkedAt(report, platform);
      return time === null
        ? t('meta.fonteNaoVerificada', { fonte })
        : t('meta.fonte', { fonte, quando: when(time) });
    })
    .join(' · ');
}

interface ReportProps {
  packId: PackId;
  report: MaintenanceReport;
  items: readonly InventoryItem[];
  manual: boolean;
  onVerify: () => void;
}

function Report({ packId, report, items, manual, onVerify }: ReportProps) {
  const { t } = useTranslation('manutencao');
  const { t: td } = useTranslation('diagnostico');
  const queryClient = useQueryClient();
  const meta = useMetaLine(report, manual);
  // A atualização encontrada vira o botão "Atualizar para…" do arquivo que sumiu.
  useAutoCheckUpdates(packId);
  const updates = useUpdatesReport(packId);
  const ignore = useIgnoreFinding(packId);
  const [showIgnored, setShowIgnored] = useState(false);
  const [removing, setRemoving] = useState<InventoryItem[] | null>(null);
  const [updating, setUpdating] = useState<InventoryItem[] | null>(null);

  const mods = new Map(items.map((item) => [item.path, item]));
  const nameOf = (item: MaintenanceItem) => mods.get(item.path)?.name ?? item.path;
  const byName = (list: MaintenanceItem[]) =>
    list.sort((a, b) => nameOf(a).localeCompare(nameOf(b), 'pt-BR'));

  const onIgnore = (item: MaintenanceItem, ignored: boolean) => {
    if (!item.finding) return;
    ignore.mutate(
      { findingId: item.finding.id, ignored },
      {
        onSuccess: () => {
          void queryClient.invalidateQueries({ queryKey: maintenanceKeys.report(packId) });
          showToast({
            kind: 'ok',
            title: td(ignored ? 'achado.ignoradoToast' : 'achado.voltouToast'),
          });
        },
        onError: (error) => {
          showToast({ kind: 'danger', title: appErrorMessage(toAppError(error)) });
        },
      },
    );
  };

  const row = (item: MaintenanceItem, unchecked: Unchecked | null = null) => {
    const mod = mods.get(item.path);
    const props: MaintenanceRowProps = {
      packId,
      item,
      mod,
      update: mod ? reportItem(updates.data, mod) : null,
      unchecked,
      onUpdate: (chosen) => {
        setUpdating([chosen]);
      },
      onRemove: (chosen) => {
        setRemoving([chosen]);
      },
      onIgnore,
      ignoring: ignore.isPending && ignore.variables.findingId === item.finding?.id,
    };
    return <MaintenanceRow key={item.path} {...props} />;
  };

  const groups = GROUPS.map((group) => ({
    group,
    list: byName(
      report.items.filter((item) => inGroup(item, group) && (showIgnored || !isIgnored(item))),
    ),
  })).filter(({ list }) => list.length > 0);
  const ignored = report.items.filter((item) => situationOf(item) !== null && isIgnored(item));
  const unchecked = byName(uncheckedItems(report));
  const newest = byName(
    report.items.filter((item) => situationOf(item) === 'noLatestMinecraft' && !isIgnored(item)),
  );
  const nothing = groups.length === 0 && unchecked.length === 0;

  return (
    <>
      {report.items.length > 0 ? (
        <div className="mtn-meta">
          <span className="mtn-meta__text">{meta}</span>
          <Button size="sm" icon={RefreshCw} onClick={onVerify}>
            {t('verificar')}
          </Button>
        </div>
      ) : null}
      <Problems report={report} onVerify={onVerify} />
      {nothing ? (
        <EmptyState
          kind="ok"
          glyph="check"
          title={t('vazio.titulo')}
          text={
            report.items.length > 0 && ignored.length === 0
              ? t('vazio.texto', { count: report.items.length })
              : undefined
          }
        />
      ) : (
        <p className="mtn-support">{t('apoio')}</p>
      )}
      {groups.map(({ group, list }) => (
        <Section
          key={group}
          title={t(`grupo.${group}`)}
          count={list.length}
          about={<GroupAbout group={group} report={report} />}
        >
          <ul className="mtn-files">{list.map((item) => row(item))}</ul>
        </Section>
      ))}
      <UncheckedSection report={report} items={unchecked} row={row} />
      {newest.length > 0 ? (
        <Section
          title={t('grupo.noLatestMinecraft')}
          count={newest.length}
          about={t('sobreGrupo.semPontos')}
        >
          <details className="disclosure mtn-collapsed">
            <summary>{t('verMods', { count: newest.length })}</summary>
            <p className="t-sm t-2">
              {t('semVersaoTexto', { versao: report.latestRelease ?? '' })}
            </p>
            <ul className="mtn-mini">
              {newest.map((item) => (
                <li key={item.path}>
                  <span className="t-strong">{nameOf(item)}</span>
                  <MaintenanceTag item={item} />
                </li>
              ))}
            </ul>
          </details>
        </Section>
      ) : null}
      {report.local > 0 ? <p className="t-xs t-3">{t('locais', { count: report.local })}</p> : null}
      {ignored.length > 0 ? (
        <div className="mtn-ignored">
          <span className="t-3">{td('secao.ignorados', { count: ignored.length })}</span>
          <Button
            variant="link"
            size="sm"
            aria-expanded={showIgnored}
            onClick={() => {
              setShowIgnored((open) => !open);
            }}
          >
            {td(showIgnored ? 'secao.esconderIgnorados' : 'secao.mostrarIgnorados')}
          </Button>
        </div>
      ) : null}
      <ReviewDialog
        packId={packId}
        items={updating}
        onClose={() => {
          setUpdating(null);
        }}
      />
      <RemoveDialog
        packId={packId}
        items={removing}
        onClose={() => {
          setRemoving(null);
        }}
        onRemoved={() => {
          setRemoving(null);
        }}
      />
    </>
  );
}

/** Um grupo: o título, quantos mods e o que o grupo significa. */
function Section({
  title,
  count,
  about,
  children,
}: {
  title: string;
  count: number;
  about: ReactNode;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id}>
      <h2 className="group-title" id={id}>
        {title}{' '}
        <span className="t-3">
          {count}
          {about ? <> · {about}</> : null}
        </span>
      </h2>
      {children}
    </section>
  );
}

function GroupAbout({ group, report }: { group: Group; report: MaintenanceReport }) {
  const { t } = useTranslation('manutencao');
  const when = useWhen();
  if (group === 'fileRemoved') return t('sobreGrupo.erro');
  if (group !== 'stale') return t('sobreGrupo.aviso');
  const saved = checkedAt(report, 'modrinth');
  return report.modrinth?.kind === 'offline' && saved !== null
    ? t('sobreGrupo.informacaoAntiga', { quando: when(saved) })
    : t('sobreGrupo.informacao');
}

/** Os mods que nenhuma plataforma respondeu. */
function UncheckedSection({
  report,
  items,
  row,
}: {
  report: MaintenanceReport;
  items: MaintenanceItem[];
  row: (item: MaintenanceItem, unchecked: Unchecked) => ReactNode;
}) {
  const { t } = useTranslation('manutencao');
  if (items.length === 0) return null;
  const reason = (item: MaintenanceItem): Unchecked => {
    const kind = problemOf(report, platformOf(item))?.kind;
    return kind === 'offline' || kind === 'missingKey' ? kind : 'other';
  };
  const offline = items.some((item) => reason(item) === 'offline');
  const platforms = PLATFORMS.filter((platform) =>
    items.some((item) => platformOf(item) === platform),
  );
  const [only] = platforms;
  const about =
    platforms.length === 1 && only
      ? t(only === 'curseforge' ? 'sobreGrupo.modsCurseforge' : 'sobreGrupo.modsModrinth')
      : null;
  return (
    <Section
      title={t(offline ? 'grupo.naoVerificadoAgora' : 'grupo.naoVerificado')}
      count={items.length}
      about={about}
    >
      <ul className="mtn-files">{items.map((item) => row(item, reason(item)))}</ul>
    </Section>
  );
}

/** Os avisos de quando uma plataforma não respondeu. */
function Problems({ report, onVerify }: { report: MaintenanceReport; onVerify: () => void }) {
  const { t } = useTranslation('manutencao');
  const when = useWhen();
  const curseforge = report.items.filter((item) => platformOf(item) === 'curseforge');
  const offline = PLATFORMS.some((platform) => problemOf(report, platform)?.kind === 'offline');
  const saved = checkedAt(report, 'modrinth');
  const waiting =
    report.curseforge?.kind === 'offline'
      ? curseforge.filter((item) => item.checkedAtMs === null).length
      : 0;
  return (
    <>
      {offline ? (
        <Alert
          kind="warn"
          title={
            report.modrinth?.kind === 'offline' && saved !== null
              ? t('semInternet.tituloComData', { quando: when(saved) })
              : t('semInternet.titulo')
          }
          actions={
            <Button size="sm" icon={RefreshCw} onClick={onVerify}>
              {t('semInternet.tentar')}
            </Button>
          }
        >
          {waiting > 0 ? (
            <div className="alert__text">{t('semInternet.curseforge', { count: waiting })}</div>
          ) : null}
        </Alert>
      ) : null}
      {report.curseforge?.kind === 'missingKey' ? (
        <Alert
          kind="warn"
          title={t('semChave.titulo', { count: curseforge.length })}
          actions={
            <Link to="/configuracoes" className={buttonVariants({ size: 'sm' })}>
              <Icon icon={Settings} />
              <span>{t('semChave.abrir')}</span>
            </Link>
          }
        >
          {hasPlatform(report, 'modrinth') && report.modrinth === null ? (
            <div className="alert__text">{t('semChave.modrinth')}</div>
          ) : null}
        </Alert>
      ) : null}
      {PLATFORMS.map((platform) => {
        const problem = problemOf(report, platform);
        return problem?.kind === 'failed' ? (
          <ErrorPanel key={platform} compact error={problem.error} onRetry={onVerify} />
        ) : null;
      })}
    </>
  );
}
