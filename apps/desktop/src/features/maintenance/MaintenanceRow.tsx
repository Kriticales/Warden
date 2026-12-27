/**
 * Uma linha da página de manutenção (protótipo aprovado, `maintRow`): o mod, a data do último
 * arquivo, a fonte, a situação, a frase, "Como sabemos" (o que a plataforma respondeu e quando)
 * e as ações.
 */
import { RefreshCw, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { ItemIcon } from '../../components/common/ItemIcon';
import { Button } from '../../components/ui/button';
import { formatDate } from '../../lib/format';
import type { InventoryItem, MaintenanceItem, PackId, UpdateItem } from '../../lib/ipc/bindings';
import { SourceTag } from '../pack-editor/mods/marks';
import { MaintenanceTag } from './MaintenanceTag';
import { evidenceField, isIgnored, platformOf, situationOf } from './model';
import { ReplacementAction } from './replacement-entry';
import { useWhen } from './when';

/** Por que um mod está sem resposta. */
export type Unchecked = 'offline' | 'missingKey' | 'other';

export interface MaintenanceRowProps {
  packId: PackId;
  item: MaintenanceItem;
  /** O item no inventário (nome, versão, ícone). */
  mod: InventoryItem | undefined;
  /** A atualização encontrada para este mod, se houver. */
  update: UpdateItem | null;
  /** Por que não há resposta, nas linhas "Não verificado". */
  unchecked?: Unchecked | null;
  onUpdate: (mod: InventoryItem) => void;
  onRemove: (mod: InventoryItem) => void;
  onIgnore: (item: MaintenanceItem, ignored: boolean) => void;
  ignoring: boolean;
}

export function MaintenanceRow({
  packId,
  item,
  mod,
  update,
  unchecked = null,
  onUpdate,
  onRemove,
  onIgnore,
  ignoring,
}: MaintenanceRowProps) {
  const { t } = useTranslation('manutencao');
  const { t: tu } = useTranslation('atualizacoes');
  const { t: td } = useTranslation('diagnostico');
  const when = useWhen();
  const name = mod?.name ?? item.path;
  const situation = situationOf(item);
  const curseforge = platformOf(item) === 'curseforge';
  const file = mod?.fileName ?? item.path;
  const params = item.finding?.finding.params ?? {};
  const projectRemoved = params.projectRemoved === 'true';
  const newer = update?.status === 'available' ? update.newVersion : null;
  const ignored = isIgnored(item);
  const latest = item.latestFile ? formatDate(Date.parse(item.latestFile)) : null;

  const lastLine = (): string | null => {
    if (unchecked === 'offline') {
      return t(curseforge ? 'linha.semConexaoCurseforge' : 'linha.semConexaoModrinth');
    }
    if (unchecked === 'missingKey') return t('linha.faltaChave');
    if (situation === 'fileRemoved' && newer && !projectRemoved) {
      const date = newer.published ?? item.latestFile;
      if (date) {
        return t('linha.ultimoDoProjeto', {
          versao: newer.number,
          data: formatDate(Date.parse(date)),
        });
      }
    }
    if (latest === null) return null;
    return t(curseforge ? 'linha.ultimoArquivo' : 'linha.ultimaAtualizacao', { data: latest });
  };

  const note = () => {
    if (situation === 'fileRemoved') {
      const gone = mod?.version
        ? t(curseforge ? 'nota.saiuVersaoCurseforge' : 'nota.saiuVersaoModrinth', {
            versao: mod.version,
          })
        : t(curseforge ? 'nota.saiuArquivoCurseforge' : 'nota.saiuArquivoModrinth', {
            arquivo: file,
          });
      return (
        <p className="mtn-file__note">
          <b className="t-danger">{t('nota.semBaixar')}</b> {gone}
          {projectRemoved ? null : ` ${t(newer ? 'nota.projetoComVersaoNova' : 'nota.projeto')}`}
        </p>
      );
    }
    if (situation === 'archived' || situation === 'abandoned') {
      return <p className="mtn-file__note">{t('nota.archived')}</p>;
    }
    return null;
  };

  /** O que a plataforma respondeu, e quando. */
  const evidence = (): string | null => {
    if (situation === null || item.checkedAtMs === null) return null;
    const quando = when(item.checkedAtMs);
    const field = evidenceField(item);
    const answered = (text: string) => `${text} ${t('consultado', { quando })}`;
    switch (situation) {
      case 'fileRemoved':
        if (!curseforge) {
          return t('evidencia.arquivoAusenteModrinth', { arquivo: file, quando });
        }
        return field === 'id'
          ? t('evidencia.arquivoAusenteCurseforge', { arquivo: file, quando })
          : answered(t('evidencia.arquivoIndisponivel', { arquivo: file }));
      case 'projectRemoved':
        if (field === 'id') {
          return t(
            curseforge ? 'evidencia.projetoAusenteCurseforge' : 'evidencia.projetoAusenteModrinth',
            { nome: name, quando },
          );
        }
        return answered(
          t(field === 'status=9' ? 'evidencia.projetoApagado' : 'evidencia.projetoIndisponivel', {
            nome: name,
          }),
        );
      case 'archived':
        return answered(
          t(curseforge ? 'evidencia.inativo' : 'evidencia.arquivadoModrinth', { nome: name }),
        );
      case 'abandoned':
        return answered(t('evidencia.abandonado', { nome: name }));
      case 'stale':
        return answered(
          t(curseforge ? 'evidencia.paradoCurseforge' : 'evidencia.paradoModrinth', {
            data: latest ?? '',
          }),
        );
      case 'noLatestMinecraft':
        return null;
    }
  };

  const proof = evidence();
  const sub = lastLine();
  const tone =
    situation === 'fileRemoved' ? 'danger' : situation && situation !== 'stale' ? 'warn' : null;

  return (
    <li className={tone ? `mtn-file mtn-file--${tone}` : 'mtn-file'}>
      <span className="mtn-file__mod">
        <ItemIcon url={mod?.iconUrl ?? null} name={name} size="sm" />
        <span className="mtn-file__titles">
          <span className="mtn-file__name">
            {name}
            {mod?.version ? <span className="t-mono t-3 mtn-file__ver"> {mod.version}</span> : null}
          </span>
          {sub ? <span className="mtn-file__sub">{sub}</span> : null}
        </span>
      </span>
      <span className="mtn-file__src">
        <SourceTag source={item.source} />
      </span>
      <span className="mtn-file__res">
        {situation === null ? (
          <span className="status status--muted">
            {t(unchecked === 'offline' ? 'grupo.naoVerificadoAgora' : 'grupo.naoVerificado')}
          </span>
        ) : (
          <>
            <MaintenanceTag item={item} />
            {ignored ? <span className="tag tag--plain">{td('achado.ignorado')}</span> : null}
          </>
        )}
      </span>
      {note()}
      {proof ? (
        <details className="disclosure mtn-file__ev">
          <summary>{t('comoSabemos')}</summary>
          <p className="t-sm t-2">{proof}</p>
        </details>
      ) : null}
      {situation !== null && mod ? (
        <div className="mtn-file__acts">
          {situation === 'fileRemoved' && newer ? (
            <Button
              size="sm"
              variant="primary"
              icon={RefreshCw}
              onClick={() => {
                onUpdate(mod);
              }}
            >
              {tu('detalhes.atualizarPara', { version: newer.number })}
            </Button>
          ) : null}
          {ReplacementAction ? (
            <ReplacementAction packId={packId} path={item.path} name={name} />
          ) : null}
          <Button
            size="sm"
            variant="danger-ghost"
            icon={Trash2}
            onClick={() => {
              onRemove(mod);
            }}
          >
            {t('remover')}
          </Button>
          {situation === 'stale' ? (
            <Button
              size="sm"
              variant="ghost"
              loading={ignoring}
              onClick={() => {
                onIgnore(item, !ignored);
              }}
            >
              {td(ignored ? 'achado.desfazerIgnorar' : 'achado.ignorar')}
            </Button>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}
