/**
 * Grafo focado (SPEC T06; ARCHITECTURE §18; protótipo `depGraph`): HTML com o SVG só nas calhas
 * entre as colunas. O mod no centro; à esquerda o que ele exige (e, com 2 níveis, o que isso
 * exige); à direita quem depende dele. Cada nó do pack é um botão que abre os detalhes (T07);
 * as dependências que faltam no pack não são itens e aparecem como texto. As linhas são
 * decorativas (`aria-hidden`): as mesmas ligações estão na lista em texto ao lado.
 */
import { Box, TriangleAlert } from 'lucide-react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';

import { ItemIcon } from '../../../components/common/ItemIcon';
import { Icon } from '../../../components/ui/icon';
import { cn } from '../../../lib/cn';
import type { FocusEdge, FocusNode, FocusReport } from '../../../lib/ipc/bindings';
import {
  DASH,
  edgeStyle,
  gutterPath,
  layoutFocus,
  ROW,
  type Column,
  type EdgeStyle,
} from './model';
import { EmbeddedNames } from './EmbeddedNames';

/** Largura das calhas entre as colunas (a do protótipo). */
const GUTTER = 72;

type ItemIcons = ReadonlyMap<string, string | null>;

/** A imagem que a lista tem do nó; o que falta no pack não está nela. */
function iconOf(node: FocusNode, icons: ItemIcons): string | null {
  return node.item ? (icons.get(node.item.path) ?? null) : null;
}

export interface FocusedGraphProps {
  report: FocusReport;
  /** Linha de baixo do nó do centro ("0.5.1.j · Modrinth"). */
  centerSub?: string | null;
  /** A imagem de cada item na lista de Mods, pelo caminho. */
  icons: ItemIcons;
  onOpen: (path: string) => void;
}

export function FocusedGraph({ report, centerSub = null, icons, onOpen }: FocusedGraphProps) {
  const { t } = useTranslation('grafoDesenho');
  const { t: tKind } = useTranslation('grafo');
  const layout = layoutFocus(report);
  const template = layout.columns
    .map((column) => (column.level === 0 ? 'minmax(0, 1.15fr)' : 'minmax(0, 1fr)'))
    .join(` ${String(GUTTER)}px `);
  return (
    <div
      className="graph"
      role="group"
      aria-label={t('regiao', { nome: report.center?.name ?? '' })}
      style={{ ['--g-h' as string]: `${String(layout.height)}px` }}
    >
      <div className="graph__cap" style={{ gridTemplateColumns: template }} aria-hidden="true">
        {layout.columns.map((column, index) => (
          <CaptionCell key={column.level} column={column} first={index === 0} t={t} />
        ))}
      </div>
      <div className="graph__body" style={{ gridTemplateColumns: template }}>
        {layout.columns.map((column, index) => (
          <ColumnWithGutter
            key={column.level}
            column={column}
            gutter={index > 0 ? (layout.gutters[index - 1] ?? []) : null}
            height={layout.height}
            y={layout.y}
            relation={layout.relation}
            centerSub={centerSub}
            icons={icons}
            onOpen={onOpen}
            t={t}
            tKind={tKind}
          />
        ))}
      </div>
      <Legend />
    </div>
  );
}

type DrawT = TFunction<'grafoDesenho'>;
type KindT = TFunction<'grafo'>;

function captionOf(level: number, t: DrawT): string {
  if (level === 0) return t('colunas.centro');
  if (level === -1) return t('colunas.precisaDe');
  if (level === 1) return t('colunas.usadoPor');
  return level < 0 ? t('colunas.nivel2Esquerda') : t('colunas.nivel2Direita');
}

function CaptionCell({ column, first, t }: { column: Column; first: boolean; t: DrawT }) {
  return (
    <>
      {first ? null : <span />}
      <span>{captionOf(column.level, t)}</span>
    </>
  );
}

interface ColumnProps {
  column: Column;
  gutter: { key: string; y1: number; y2: number; style: EdgeStyle }[] | null;
  height: number;
  y: Map<string, number>;
  relation: Map<string, FocusEdge>;
  centerSub: string | null;
  icons: ItemIcons;
  onOpen: (path: string) => void;
  t: DrawT;
  tKind: KindT;
}

function ColumnWithGutter({
  column,
  gutter,
  height,
  y,
  relation,
  centerSub,
  icons,
  onOpen,
  t,
  tKind,
}: ColumnProps) {
  return (
    <>
      {gutter ? (
        <svg
          className="ggutter"
          viewBox={`0 0 ${String(GUTTER)} ${String(height)}`}
          width={GUTTER}
          height={height}
          preserveAspectRatio="none"
          aria-hidden="true"
          focusable="false"
        >
          {gutter.map((line) => (
            <path
              key={line.key}
              className={`gedge gedge--${line.style}`}
              d={gutterPath(line, GUTTER)}
              strokeDasharray={DASH[line.style]}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        </svg>
      ) : null}
      {column.level === 0 ? (
        // O centro não tem altura fixa: com muitos mods embutidos o cartão cresce e a área
        // cresce junto (as colunas e as calhas ficam centralizadas na mesma linha).
        <div className="gcol gcol--center" style={{ minHeight: height }}>
          {column.nodes[0] ? (
            <CenterNode
              node={column.nodes[0]}
              sub={centerSub}
              icon={iconOf(column.nodes[0], icons)}
              onOpen={onOpen}
              t={t}
            />
          ) : null}
        </div>
      ) : (
        <ul className="gcol" style={{ height }} aria-label={captionOf(column.level, t)}>
          {column.nodes.map((node) => (
            <li
              key={node.key}
              className="gcol__slot"
              style={{ top: (y.get(node.key) ?? 0) - ROW / 2, height: ROW }}
            >
              <GraphNode
                node={node}
                edge={relation.get(node.key)}
                icon={iconOf(node, icons)}
                onOpen={onOpen}
                t={t}
                tKind={tKind}
              />
            </li>
          ))}
          {column.hidden > 0 ? (
            <li className="gcol__more t-xs t-3">{t('no.mais', { count: column.hidden })}</li>
          ) : null}
        </ul>
      )}
    </>
  );
}

function GraphNode({
  node,
  edge,
  icon,
  onOpen,
  t,
  tKind,
}: {
  node: FocusNode;
  edge: FocusEdge | undefined;
  icon: string | null;
  onOpen: (path: string) => void;
  t: DrawT;
  tKind: KindT;
}) {
  const style = edge ? edgeStyle(edge.kind) : 'required';
  const sub = [
    node.item ? t('no.noPack') : t('no.falta'),
    node.library ? t('no.biblioteca') : null,
    node.embedded.length > 0 ? t('no.embutidas', { count: node.embedded.length }) : null,
  ]
    .filter(Boolean)
    .join(' · ');
  const body = (
    <>
      {style === 'incompatible' ? (
        <Icon icon={TriangleAlert} className="gnode__alert" />
      ) : (
        <ItemIcon url={icon} name={node.label} size="sm" />
      )}
      <span className="gnode__txt">
        <span className="gnode__name">{node.label}</span>
        <span className="gnode__sub">
          {sub}
          {edge ? <span className="gnode__kind"> · {tKind(`tipo.${edge.kind}`)}</span> : null}
        </span>
      </span>
    </>
  );
  const className = cn('gnode', `gnode--${style}`, !node.item && 'gnode--missing');
  const item = node.item;
  if (!item) {
    return <div className={className}>{body}</div>;
  }
  return (
    <button
      type="button"
      className={className}
      title={node.label}
      onClick={() => {
        onOpen(item.path);
      }}
    >
      {body}
    </button>
  );
}

function CenterNode({
  node,
  sub,
  icon,
  onOpen,
  t,
}: {
  node: FocusNode;
  sub: string | null;
  icon: string | null;
  onOpen: (path: string) => void;
  t: DrawT;
}) {
  const item = node.item;
  const inside = node.embedded.length > 0;
  return (
    <button
      type="button"
      className="gcenter"
      onClick={() => {
        if (item) onOpen(item.path);
      }}
    >
      <ItemIcon url={icon} name={node.label} size="lg" />
      <span className="gcenter__txt">
        <span className="gcenter__name">{node.label}</span>
        {sub || node.library ? (
          <span className="gcenter__sub">
            {[sub, node.library ? t('no.biblioteca') : null].filter(Boolean).join(' · ')}
          </span>
        ) : null}
        {inside ? (
          <span className="gcenter__inside">
            <Icon icon={Box} size="sm" />
            <span>
              {t('no.dentroDele')} <EmbeddedNames embedded={node.embedded} />
            </span>
          </span>
        ) : null}
      </span>
    </button>
  );
}

/** Legenda com uma dica curta em cada tipo, para quem não conhece os termos (P2). */
function Legend() {
  const { t } = useTranslation('grafoDesenho');
  const entries: [EdgeStyle, string, string][] = [
    ['required', t('legenda.obrigatoria'), t('legenda.dicas.obrigatoria')],
    ['optional', t('legenda.opcional'), t('legenda.dicas.opcional')],
    ['incompatible', t('legenda.incompativel'), t('legenda.dicas.incompativel')],
    ['inferred', t('legenda.inferida'), t('legenda.dicas.inferida')],
  ];
  return (
    <ul className="graph__legend" aria-label={t('legenda.titulo')}>
      {entries.map(([style, text, hint]) => (
        <li key={style}>
          <svg width="28" height="8" aria-hidden="true" focusable="false">
            <path className={`gedge gedge--${style}`} d="M0 4h28" strokeDasharray={DASH[style]} />
          </svg>
          {style === 'incompatible' ? <Icon icon={TriangleAlert} size="sm" /> : null}
          <span>
            <b>{text}</b>: <span className="t-3">{hint}</span>
          </span>
        </li>
      ))}
      <li>
        <Icon icon={Box} size="sm" />
        <span>
          <b>{t('legenda.embutida')}</b>: <span className="t-3">{t('legenda.dicas.embutida')}</span>
        </span>
      </li>
    </ul>
  );
}
