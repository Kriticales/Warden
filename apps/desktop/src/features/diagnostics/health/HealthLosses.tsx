/**
 * "O que tirou pontos" (`healthLosses()` do design system; SPEC T14): um bloco por categoria, na
 * ordem da tabela, com os pontos. Nas categorias dos achados e da manutenção, um motivo por
 * linha, com o link para o item e o botão **Ignorar** nos ignoráveis (`ignore.ts`); nas dos
 * testes, uma frase com o link para o teste. Os ignorados (`IgnoredLosses`) vêm riscados, com
 * "(ignorado por você)", os pontos que tirariam e **Voltar a contar**. Lista longa começa recolhida
 * (`ShortList`): num pack antigo, quase todo mod está "sem versão nova".
 */
import { Link } from '@tanstack/react-router';
import { Fragment, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '../../../components/ui/button';
import { Tooltip } from '../../../components/ui/tooltip';
import type {
  CrashGroupView,
  HealthLine,
  HealthReason,
  PackId,
  ReportFinding,
} from '../../../lib/ipc/bindings';
import { formatDuration, formatMemory } from '../../test/text';
import { crashTitle } from '../crashes/text';
import { findingTitle } from '../text';
import { canIgnore, ignoreIdOf } from './ignore';

/** O que a tela já leu e as linhas citam. */
export interface LossesContext {
  packId: PackId;
  /** Os achados do relatório, pelo id. */
  findings: ReadonlyMap<string, ReportFinding>;
  /** Os grupos de Travamentos, pela assinatura. */
  crashes: ReadonlyMap<string, CrashGroupView>;
  /** Quantas sessões contam em "Travamentos recentes". */
  recentSessions: number;
}

/** O motivo de um botão: o id na lista de ignorados do pack e a categoria dele. */
export interface IgnoreTarget {
  id: string;
  category: HealthLine['category'];
}

export interface IgnoreActions {
  /** O id cujo comando está rodando: até ele terminar, nenhum outro botão responde. */
  busyId: string | null;
  onChange: (target: IgnoreTarget, ignored: boolean) => void;
}

type FindingReason = Extract<HealthReason, { kind: 'finding' }>;
type Translate = ReturnType<typeof useTranslation<'saude'>>['t'];

/** Quantos motivos uma lista mostra antes de "Mostrar mais". */
const SHORT_LIST = 5;

export function HealthLosses({
  lines,
  context,
  actions,
}: {
  lines: HealthLine[];
  context: LossesContext;
  actions: IgnoreActions;
}) {
  const { t } = useTranslation('saude');
  return (
    <ul className="losses">
      {lines.map((line) => {
        const name = t(`categoria.${line.category}`);
        const limit =
          line.rawPoints > line.points ? <span className="t-3"> {t('limite')}</span> : null;
        const byTests =
          line.category === 'lastTest' ||
          line.category === 'crashes' ||
          line.category === 'performance';
        if (byTests) {
          return (
            <li key={line.category}>
              <Points value={line.points} />
              <span className="losses__txt">
                <b>{t('comResumo', { categoria: name })}</b>{' '}
                <SessionReasons line={line} context={context} />
                {limit}
              </span>
            </li>
          );
        }
        const summary = summaryOf(line, t);
        return (
          <li key={line.category} className="has-whys">
            <Points value={line.points} />
            <div className="losses__txt">
              <b>{summary === '' ? name : t('comResumo', { categoria: name })}</b> {summary}
              {limit}
              <ShortList className="losses__whys" name={name} items={line.reasons}>
                {(reason) => {
                  const id = canIgnore(reason) ? ignoreIdOf(reason) : null;
                  const text = reasonText(reason, line.category, context, t);
                  return (
                    <li key={reasonKey(reason)} className="losses__why">
                      <span className="losses__what">
                        <ItemLink packId={context.packId} path={text.item} label={text.short} />
                      </span>
                      {id !== null ? (
                        <Tooltip content={t('ignorar.dica')}>
                          <Button
                            variant="ghost"
                            size="sm"
                            data-ignorar={id}
                            aria-label={t('ignorar.rotulo', { motivo: text.full })}
                            {...busyProps(actions, id)}
                            onClick={() => {
                              actions.onChange({ id, category: line.category }, true);
                            }}
                          >
                            {t('ignorar.botao')}
                          </Button>
                        </Tooltip>
                      ) : null}
                    </li>
                  );
                }}
              </ShortList>
            </div>
          </li>
        );
      })}
    </ul>
  );
}

/** Os motivos ignorados, um por linha. `id` nulo: sem botão (nenhum motivo assim é ignorado hoje). */
export function IgnoredLosses({
  items,
  context,
  actions,
}: {
  items: { reason: HealthReason; category: HealthLine['category']; id: string | null }[];
  context: LossesContext;
  actions: IgnoreActions;
}) {
  const { t } = useTranslation('saude');
  return (
    <ShortList className="losses" name={t('ignoradosTitulo')} items={items}>
      {({ reason, category, id }) => {
        const text = reasonText(reason, category, context, t);
        return (
          <li key={reasonKey(reason)} className="is-ignored has-whys">
            <Points value={reason.points} />
            <div className="losses__txt losses__why">
              <span className="losses__what">
                <s>
                  <ItemLink packId={context.packId} path={text.item} label={text.full} />
                </s>{' '}
                <span className="t-3">{t('ignorado')}</span>
              </span>
              {id !== null ? (
                <Button
                  variant="ghost"
                  size="sm"
                  data-voltar={id}
                  aria-label={t('ignorar.voltarRotulo', { motivo: text.full })}
                  {...busyProps(actions, id)}
                  onClick={() => {
                    actions.onChange({ id, category }, false);
                  }}
                >
                  {t('ignorar.voltar')}
                </Button>
              ) : null}
            </div>
          </li>
        );
      }}
    </ShortList>
  );
}

/**
 * Os primeiros itens e, se houver mais, o botão que abre o resto no lugar. A escolha vale enquanto
 * a lista está na tela. `name`: de que lista é o botão, para o leitor de tela.
 */
function ShortList<T>({
  items,
  name,
  className,
  children,
}: {
  items: T[];
  name: string;
  className: string;
  children: (item: T) => ReactNode;
}) {
  const { t } = useTranslation('saude');
  const [open, setOpen] = useState(false);
  const hidden = items.length - SHORT_LIST;
  const label = open ? t('mostrarMenos') : t('mostrarMais', { n: hidden });
  return (
    <>
      <ul className={className}>
        {(open ? items : items.slice(0, SHORT_LIST)).map((item) => children(item))}
      </ul>
      {hidden > 0 ? (
        <Button
          variant="link"
          className="health-panel__more"
          aria-expanded={open}
          aria-label={t('mostrarRotulo', { acao: label, lista: name })}
          onClick={() => {
            setOpen(!open);
          }}
        >
          {label}
        </Button>
      ) : null}
    </>
  );
}

/**
 * Ocupado sem `disabled`: um botão desabilitado perde o foco do teclado antes de a nota nova
 * chegar. O clique durante a espera é recusado em `onChange`.
 */
function busyProps({ busyId }: IgnoreActions, id: string) {
  return busyId === null ? {} : { 'aria-disabled': true, 'aria-busy': busyId === id };
}

function Points({ value }: { value: number }) {
  const { t } = useTranslation('saude');
  return (
    <span className="losses__pts" aria-label={t('pontosRotulo', { pontos: value })}>
      {t('pontos', { pontos: value })}
    </span>
  );
}

/** O resumo ao lado do nome da categoria (vazio em Manutenção: as linhas já dizem tudo). */
function summaryOf(line: HealthLine, t: Translate): string {
  const findings = line.reasons.filter(
    (reason): reason is FindingReason => reason.kind === 'finding',
  );
  const parts: string[] = [];
  switch (line.category) {
    case 'problems': {
      const errors = findings.filter((reason) => reason.severity === 'error').length;
      const warnings = findings.length - errors;
      if (errors > 0) parts.push(t('erros', { count: errors }));
      if (warnings > 0) parts.push(t('avisos', { count: warnings }));
      return joinParts(parts, t);
    }
    case 'mixins': {
      const high = findings.filter((reason) => reason.risk === 'high').length;
      const medium = findings.length - high;
      if (high > 0) parts.push(t('riscoAlto', { count: high }));
      if (medium > 0) parts.push(t('riscoMedio', { count: medium }));
      return joinParts(parts, t);
    }
    case 'download':
      return t('download', { count: findings.length });
    case 'maintenance':
    case 'lastTest':
    case 'crashes':
    case 'performance':
      return '';
  }
}

/**
 * O texto de um motivo que não vem dos testes: o da linha (`short`), o que se entende fora do
 * bloco da categoria (`full`: o grupo dos ignorados e o nome do botão) e o item do link.
 */
function reasonText(
  reason: HealthReason,
  category: HealthLine['category'],
  context: LossesContext,
  t: Translate,
): { short: string; full: string; item: string | null } {
  if (reason.kind === 'noNewVersion') {
    const text = t('semVersaoNova', { nome: reason.name, meses: reason.months });
    return { short: text, full: text, item: reason.item };
  }
  if (reason.kind !== 'finding') return { short: '', full: '', item: null };
  const nome = itemName(reason, context) ?? t('achado');
  const both = (text: string) => ({ short: text, full: text, item: reason.item });
  if (category === 'download') {
    return {
      short: t('nomeEntreAspas', { nome }),
      full: t('baixarAMao', { nome }),
      item: reason.item,
    };
  }
  if (category === 'maintenance') {
    return both(t(reason.rule === 'I_PRERELEASE' ? 'alfaOuBeta' : 'arquivado', { nome }));
  }
  const entry = context.findings.get(reason.findingId);
  return both(entry ? findingTitle(entry) : t('achado'));
}

/** "2 erros e 1 aviso". */
function joinParts(parts: string[], t: Translate): string {
  const [first, second] = parts;
  if (first === undefined) return '';
  return second === undefined ? first : t('e', { a: first, b: second });
}

/** Itens separados por "; ". */
function Joined({ items }: { items: ReactNode[] }) {
  return (
    <>
      {items.map((item, index) => (
        // A ordem dos motivos é fixa: o índice não muda entre leituras.
        <Fragment key={index}>
          {index > 0 ? '; ' : null}
          {item}
        </Fragment>
      ))}
    </>
  );
}

function reasonKey(reason: HealthReason): string {
  switch (reason.kind) {
    case 'finding':
      return reason.findingId;
    case 'noNewVersion':
      return reason.ignoreId;
    case 'crash':
      return `crash:${reason.signature}`;
    case 'lastTest':
    case 'slowLoad':
    case 'lowMemory':
      return reason.kind;
  }
}

/** O nome do item do achado: o do relatório ou, sem ele, o arquivo (`mods/clumps.pw.toml` → `clumps`). */
function itemName(reason: FindingReason, context: LossesContext): string | null {
  const entry = context.findings.get(reason.findingId);
  const item = entry?.items.find((candidate) => candidate.path === reason.item) ?? entry?.items[0];
  if (item) return item.name;
  const file = reason.item?.split('/').pop();
  return file ? file.replace(/\.pw\.toml$/, '') : null;
}

/** Link para o item na lista de Mods (texto simples quando o item não está no pack). */
function ItemLink({ packId, path, label }: { packId: PackId; path: string | null; label: string }) {
  if (path === null) return <>{label}</>;
  return (
    <Link to="/packs/$packId/mods" params={{ packId }} search={{ item: path }} className="link">
      {label}
    </Link>
  );
}

/** Link para o resultado de um teste. */
function SessionLink({
  packId,
  session,
  children,
}: {
  packId: PackId;
  session: string;
  children: ReactNode;
}) {
  return (
    <Link
      to="/packs/$packId/teste"
      params={{ packId }}
      search={{ sessao: session }}
      className="link"
    >
      {children}
    </Link>
  );
}

/** "Último teste", "Travamentos recentes" e "Desempenho": o que aconteceu e o teste. */
function SessionReasons({ line, context }: { line: HealthLine; context: LossesContext }) {
  const { t } = useTranslation('saude');
  const { packId } = context;
  if (line.category === 'crashes') {
    const crashes = line.reasons.filter(
      (reason): reason is Extract<HealthReason, { kind: 'crash' }> => reason.kind === 'crash',
    );
    return (
      <>
        {t('causas', { count: crashes.length, sessoes: context.recentSessions })}{' '}
        <Joined
          items={crashes.map((reason) => {
            const group = context.crashes.get(reason.signature);
            return (
              <SessionLink key={reason.signature} packId={packId} session={reason.session}>
                {group ? crashTitle(group) : t('travamento')}
              </SessionLink>
            );
          })}
        />
      </>
    );
  }
  return (
    <Joined
      items={line.reasons.map((reason) => {
        switch (reason.kind) {
          case 'lastTest':
            return (
              <Fragment key={reason.kind}>
                {t(`ultimoTeste.${reason.state}`)}
                {reason.session !== null ? (
                  <>
                    {' '}
                    <SessionLink packId={packId} session={reason.session}>
                      {t('verTeste')}
                    </SessionLink>
                  </>
                ) : null}
              </Fragment>
            );
          case 'slowLoad':
            return (
              <Fragment key={reason.kind}>
                {t('lento', {
                  agora: formatDuration(reason.loadedMs),
                  antes: formatDuration(reason.goodMs),
                  mais: Math.round((reason.loadedMs / reason.goodMs - 1) * 100),
                })}{' '}
                <SessionLink packId={packId} session={reason.session}>
                  {t('verTeste')}
                </SessionLink>
              </Fragment>
            );
          case 'lowMemory':
            return (
              <Fragment key={reason.kind}>
                {t('memoriaAbaixo', {
                  memoria: formatMemory(reason.memoryMb),
                  sugestao: formatMemory(reason.suggestedMb),
                })}{' '}
                <SessionLink packId={packId} session={reason.session}>
                  {t('verTeste')}
                </SessionLink>
              </Fragment>
            );
          case 'finding':
          case 'noNewVersion':
          case 'crash':
            return null;
        }
      })}
    />
  );
}
