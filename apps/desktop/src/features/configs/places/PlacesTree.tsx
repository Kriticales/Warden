/**
 * A árvore da seção Configs em três grupos (esboço aprovado `design/bug-01/configs.html`,
 * opção 1): **No pack**, **Só no teste** e **Só neste computador**. Cada grupo é uma árvore de
 * pastas (as preferências pessoais, uma lista com nomes amigáveis e cadeado). "Do pack" mostra só o
 * primeiro e, enquanto não há teste local, também as pessoais (`groupFiles`).
 *
 * Teclado: só um item por vez fica na ordem do Tab (o último que recebeu o foco; senão o
 * escolhido, ou a pasta fechada que o esconde; senão o primeiro); as setas para cima e para baixo
 * andam entre os itens visíveis dos três grupos, a seta para a direita abre a pasta e a para a
 * esquerda fecha; Enter e Espaço são o clique. O foco é um contorno fino por dentro do item (o contorno
 * grosso do botão era a "borda branca" do relatório de bugs nº 1).
 *
 * Cada linha e o cabeçalho "Só no teste" têm o ⋯ com as ações (`TreeMenu`; ADR-0172); o clique
 * direito e Shift+F10 (ou a tecla de menu) na linha abrem o mesmo menu. O ⋯ fica dentro do item, que
 * por isso não é um `<button>`, e não muda a seleção.
 */
import {
  ChevronRight,
  Ellipsis,
  File,
  FileCode,
  Folder,
  FolderOpen,
  Gamepad2,
  Lock,
  Map as MapIcon,
  Monitor,
  Users,
  type LucideIcon,
} from 'lucide-react';
import {
  Fragment,
  useId,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type HTMLAttributes,
  type KeyboardEvent,
  type MouseEvent,
} from 'react';
import { useTranslation } from 'react-i18next';

import { MenuAt } from '../../../components/ui/menu';
import type { PlacedConfig } from '../../../lib/ipc/bindings';
import { buildTree, baseName, languageOf, type DirNode, type TreeNode } from '../model';
import type { PlaceActions } from './actions';
import { canMarkPersonal, friendlyKey, PACK, TEST, type Groups, type View } from './model';
import { TreeMenuItems, type MenuTarget } from './TreeMenu';

export interface PlacesTreeProps {
  groups: Groups;
  view: View;
  selected: string | null;
  /** Caminho do arquivo com alterações não salvas. */
  dirty: string | null;
  /** As pastas abertas; ficam com a seção, para continuarem abertas quando a árvore é refeita. */
  open: ReadonlySet<string>;
  onOpenChange: (update: (current: ReadonlySet<string>) => ReadonlySet<string>) => void;
  /** Abre todas as pastas (algum filtro ligado). */
  expandAll: boolean;
  /** Arquivos só no teste quando a vista é "Do pack" (o aviso com "Ver no teste local"). */
  onlyTestCount: number;
  actions: PlaceActions;
  onSelect: (path: string) => void;
  onShowTest: () => void;
}

/** As chaves dos itens desenhados, na ordem da tela: a pasta (`prefixo+caminho`) ou o arquivo
 * (caminho). */
function visibleKeys(
  nodes: readonly TreeNode[],
  prefix: string,
  isOpen: (prefix: string, node: DirNode) => boolean,
): string[] {
  return nodes.flatMap((node) => {
    if (node.kind === 'file') return [node.path];
    const key = `${prefix}${node.path}`;
    return isOpen(prefix, node) ? [key, ...visibleKeys(node.children, prefix, isOpen)] : [key];
  });
}

function fileIcon(path: string): LucideIcon {
  const language = languageOf(path);
  return language === 'javascript' || language === 'typescript' ? FileCode : File;
}

function friendlyIcon(path: string): LucideIcon {
  const key = friendlyKey(path);
  if (key === 'opcoes' || key === 'optifine' || key === 'shaders') return Gamepad2;
  if (key === 'minimapa' || key === 'mapa') return MapIcon;
  return File;
}

/** As pastas (e as de cima) com algum arquivo que pode mudar de lugar: só elas têm o que fazer. */
function movableDirs(
  files: readonly PlacedConfig[],
  mark: 'bringable' | 'removable',
): ReadonlySet<string> {
  const dirs = new Set<string>();
  for (const file of files) {
    if (!file[mark]) continue;
    for (let end = file.path.lastIndexOf('/'); end > 0; end = file.path.lastIndexOf('/', end - 1)) {
      dirs.add(file.path.slice(0, end));
    }
  }
  return dirs;
}

/** O menu aberto: de que linha, onde e quem recebe o foco quando ele fecha. */
interface OpenMenu {
  /** A chave da linha (`data-item`) ou {@link TEST_GROUP}. */
  key: string;
  target: MenuTarget;
  point: { x: number; y: number };
  open: boolean;
}

/** A chave do cabeçalho "Só no teste". */
const TEST_GROUP = 'grupo:teste';

/** A linha da árvore em que o elemento está (ou ele mesmo); `null` no cabeçalho do grupo. */
function rowOf(element: Element | null): HTMLElement | null {
  return element?.closest<HTMLElement>('[role="treeitem"]') ?? null;
}

/** Move o foco entre os itens visíveis (todas as árvores da coluna). */
function moveFocus(root: HTMLElement, step: 1 | -1 | 'first' | 'last') {
  const items = Array.from(root.querySelectorAll<HTMLElement>('[role="treeitem"]'));
  const current = items.findIndex((item) => item.contains(document.activeElement));
  const next =
    step === 'first'
      ? 0
      : step === 'last'
        ? items.length - 1
        : Math.min(Math.max(current + step, 0), items.length - 1);
  const target = items[next];
  target?.focus();
}

export function PlacesTree({
  groups,
  view,
  selected,
  dirty,
  open,
  onOpenChange,
  expandAll,
  onlyTestCount,
  actions,
  onSelect,
  onShowTest,
}: PlacesTreeProps) {
  const { t } = useTranslation('configs');
  const root = useRef<HTMLDivElement>(null);
  const byPath = new Map<string, PlacedConfig>();
  for (const file of [...groups.pack, ...groups.test, ...groups.personal]) {
    byPath.set(file.path, file);
  }
  const toggle = (key: string, force?: boolean) => {
    onOpenChange((current) => {
      const next = new Set(current);
      const isOpen = next.has(key);
      if (force === true || (force === undefined && !isOpen)) next.add(key);
      else next.delete(key);
      return next;
    });
  };
  const isOpen = (prefix: string, node: DirNode) => expandAll || open.has(`${prefix}${node.path}`);

  // O item que fica no Tab. O último com foco vale até outro arquivo ser escolhido.
  const [focused, setFocused] = useState<{ key: string; selected: string | null } | null>(null);
  const packTree = useMemo(() => buildTree(groups.pack), [groups.pack]);
  const testTree = useMemo(() => buildTree(groups.test), [groups.test]);
  const visible = [
    ...visibleKeys(packTree, PACK, isOpen),
    ...visibleKeys(testTree, TEST, isOpen),
    ...groups.personal.map((file) => file.path),
  ];
  const place = selected === null ? undefined : byPath.get(selected)?.place;
  const selectedPrefix = place === 'pack' ? PACK : TEST;
  // O escolhido vem depois das pastas dele: o último que serve é ele, ou a pasta fechada.
  const selectedKey =
    selected === null || place === undefined
      ? undefined
      : visible.findLast(
          (key) => key === selected || `${selectedPrefix}${selected}`.startsWith(`${key}/`),
        );
  const tabKey =
    focused?.selected === selected && visible.includes(focused.key)
      ? focused.key
      : (selectedKey ?? visible[0]);
  const tabFor = (key: string): 0 | -1 => (key === tabKey ? 0 : -1);
  const onFocus = (event: FocusEvent<HTMLDivElement>) => {
    const key = (event.target as HTMLElement).dataset.item;
    if (key !== undefined && key !== tabKey) setFocused({ key, selected });
  };

  // Um menu só para a árvore, na linha pedida. Fechado, ele guarda a linha: o menu termina de sair
  // da tela depois de um item abrir a confirmação, que devolve o foco ao ⋯.
  const ids = useId();
  const [menu, setMenu] = useState<OpenMenu | null>(null);
  const withBringable = useMemo(() => movableDirs(groups.test, 'bringable'), [groups.test]);
  const withRemovable = useMemo(() => movableDirs(groups.pack, 'removable'), [groups.pack]);
  const idOf = (key: string, part: 'nome' | 'fim' | 'menu') =>
    `${ids}-${part}-${encodeURIComponent(key)}`;
  const menuOpen = (key: string) => menu?.open === true && menu.key === key;
  const showMenu = (key: string, target: MenuTarget, point: OpenMenu['point']) => {
    setMenu({ key, target, point, open: true });
  };
  const below = (element: Element) => {
    const box = element.getBoundingClientRect();
    return { x: box.left, y: box.bottom };
  };
  const moreButton = (key: string, name: string, target: MenuTarget, tabIndex?: 0 | -1) => (
    <button
      type="button"
      id={idOf(key, 'menu')}
      className="ctree__more"
      aria-label={t('arvore.maisAcoesDe', { nome: name })}
      aria-haspopup="menu"
      aria-expanded={menuOpen(key)}
      title={t('arvore.maisAcoes')}
      tabIndex={tabIndex}
      onClick={(event) => {
        event.stopPropagation();
        if (menuOpen(key)) setMenu((current) => current && { ...current, open: false });
        else showMenu(key, target, below(event.currentTarget));
      }}
    >
      <Ellipsis className="icon" aria-hidden="true" />
    </button>
  );

  /** O que toda linha tem: o clique, o teclado e o menu, se houver (`target`). */
  const row = (
    key: string,
    target: MenuTarget | null,
    activate: () => void,
  ): HTMLAttributes<HTMLDivElement> & { 'data-item': string } => ({
    role: 'treeitem',
    tabIndex: tabFor(key),
    'data-item': key,
    'aria-labelledby': `${idOf(key, 'nome')} ${idOf(key, 'fim')}`,
    onClick: activate,
    onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => {
      // As teclas do ⋯ são dele.
      if (event.target !== event.currentTarget) return;
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        activate();
      } else if (
        target &&
        (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))
      ) {
        event.preventDefault();
        showMenu(key, target, below(event.currentTarget));
      }
    },
    onContextMenu: (event: MouseEvent<HTMLDivElement>) => {
      event.preventDefault();
      if (!target) return;
      // Sem o botão direito, foi a tecla de menu: não há ponto do mouse.
      const byMouse = event.button === 2;
      showMenu(
        key,
        target,
        byMouse ? { x: event.clientX, y: event.clientY } : below(event.currentTarget),
      );
    },
  });

  const marks = (file: PlacedConfig) => (
    <span className="ctree__end" id={idOf(file.path, 'fim')}>
      {dirty === file.path ? (
        <span className="mk mk--dirty" title={t('arvore.naoSalvo')}>
          <span className="sr-only">{t('arvore.naoSalvo')}</span>
        </span>
      ) : null}
      {file.place === 'pack' && file.differs ? (
        <span
          className="mk mk--diff"
          title={
            view === 'pack'
              ? t('arvore.testeDifere', { count: file.differences })
              : t('arvore.difereDoPack', { count: file.differences })
          }
        >
          {file.differences}
          <span className="sr-only">
            {view === 'pack'
              ? t('arvore.testeDifere', { count: file.differences })
              : t('arvore.difereDoPack', { count: file.differences })}
          </span>
        </span>
      ) : null}
      {file.binary ? <span className="t-3">{t('arvore.binario')}</span> : null}
    </span>
  );

  const render = (prefix: string, node: TreeNode, level: number) => {
    if (node.kind === 'dir') {
      const expanded = isOpen(prefix, node);
      const key = `${prefix}${node.path}`;
      const place = prefix === PACK ? 'pack' : 'test';
      const target: MenuTarget | null = (place === 'pack' ? withRemovable : withBringable).has(
        node.path,
      )
        ? {
            kind: 'dir',
            place,
            path: node.path,
            files: groups[place].filter((file) => file.path.startsWith(`${node.path}/`)),
          }
        : null;
      return (
        <Fragment key={key}>
          <div
            {...row(key, target, () => {
              toggle(key, !expanded);
            })}
            aria-level={level}
            aria-expanded={expanded}
            aria-selected={false}
            className="ctree__item ctree__item--dir"
            style={{ '--lvl': level - 1 } as React.CSSProperties}
            data-dir={key}
          >
            <ChevronRight className="icon ctree__chev" aria-hidden="true" />
            {expanded ? (
              <FolderOpen className="icon" aria-hidden="true" />
            ) : (
              <Folder className="icon" aria-hidden="true" />
            )}
            <span className="ctree__name" id={idOf(key, 'nome')}>
              {node.name}
            </span>
            <span className="ctree__end" id={idOf(key, 'fim')}>
              {node.count}
            </span>
            {target ? moreButton(key, node.path, target, tabFor(key)) : null}
          </div>
          {expanded ? (
            <div role="group">{node.children.map((child) => render(prefix, child, level + 1))}</div>
          ) : null}
        </Fragment>
      );
    }
    const file = byPath.get(node.path);
    if (!file) return null;
    const Icon = fileIcon(node.path);
    // Quem pode sair do pack também pode ser pessoal: sem isso, o menu ficaria vazio.
    const target: MenuTarget | null = canMarkPersonal(file) ? { kind: 'file', file } : null;
    return (
      <div
        key={`${prefix}${node.path}`}
        {...row(node.path, target, () => {
          onSelect(node.path);
        })}
        aria-level={level}
        aria-selected={selected === node.path}
        className="ctree__item ctree__item--file"
        style={{ '--lvl': level - 1 } as React.CSSProperties}
        title={node.path}
      >
        <span aria-hidden="true" />
        <Icon className="icon" aria-hidden="true" />
        <span className="ctree__name" id={idOf(node.path, 'nome')}>
          {node.name}
        </span>
        {marks(file)}
        {target ? moreButton(node.path, node.name, target, tabFor(node.path)) : null}
      </div>
    );
  };

  const folderTree = (prefix: string, nodes: TreeNode[], label: string) => (
    <div
      role="tree"
      aria-label={label}
      className="ctree"
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onFocus={onFocus}
    >
      {nodes.map((node) => render(prefix, node, 1))}
    </div>
  );

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const all = root.current;
    if (!all) return;
    // O foco pode estar no ⋯ da linha (é para lá que ele volta depois de uma confirmação).
    const target = rowOf(event.target as HTMLElement);
    if (!target) return;
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        moveFocus(all, 1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        moveFocus(all, -1);
        break;
      case 'Home':
        event.preventDefault();
        moveFocus(all, 'first');
        break;
      case 'End':
        event.preventDefault();
        moveFocus(all, 'last');
        break;
      case 'ArrowRight':
      case 'ArrowLeft': {
        const key = target.dataset.dir;
        if (key) {
          event.preventDefault();
          toggle(key, event.key === 'ArrowRight');
        }
        break;
      }
      default:
        break;
    }
  };

  const personalGroup = (
    <>
      <div className="tgroup tgroup--own">
        <Lock className="icon" aria-hidden="true" />
        {t('grupos.pessoal')}
        <span className="tgroup__n">{groups.personal.length}</span>
      </div>
      <p className="ctree__note">{t('grupos.pessoalNota')}</p>
      {groups.personal.length > 0 ? (
        <div
          role="tree"
          aria-label={t('grupos.pessoalArvore')}
          className="ctree"
          tabIndex={-1}
          onKeyDown={onKeyDown}
          onFocus={onFocus}
        >
          {groups.personal.map((file) => {
            const key = friendlyKey(file.path);
            const Icon = friendlyIcon(file.path);
            const target: MenuTarget = { kind: 'file', file };
            const name = key ? t(`pessoal.nomes.${key}`) : baseName(file.path);
            return (
              <div
                key={file.path}
                {...row(file.path, target, () => {
                  onSelect(file.path);
                })}
                aria-level={1}
                aria-selected={selected === file.path}
                className="ctree__item ctree__item--file ctree__item--friendly"
                title={file.path}
              >
                <span aria-hidden="true" />
                <Icon className="icon" aria-hidden="true" />
                <span className="ctree__name" id={idOf(file.path, 'nome')}>
                  {name}
                  {key ? <span className="ctree__sub">{baseName(file.path)}</span> : null}
                </span>
                <span className="ctree__end" id={idOf(file.path, 'fim')}>
                  {dirty === file.path ? (
                    <span className="mk mk--dirty" title={t('arvore.naoSalvo')}>
                      <span className="sr-only">{t('arvore.naoSalvo')}</span>
                    </span>
                  ) : null}
                  <span className="mk mk--own" title={t('pessoal.marca')}>
                    <Lock className="icon" aria-hidden="true" />
                    <span className="sr-only">{t('pessoal.marca')}</span>
                  </span>
                </span>
                {moreButton(file.path, name, target, tabFor(file.path))}
              </div>
            );
          })}
        </div>
      ) : null}
    </>
  );

  return (
    <div ref={root} className="ctrees">
      {view === 'pack' ? (
        <>
          {groups.pack.length > 0 ? (
            folderTree(PACK, packTree, t('grupos.packArvore'))
          ) : (
            <p className="ctree__note">{t('arvore.nenhumNoPack')}</p>
          )}
          {onlyTestCount > 0 ? (
            <div className="hintbox">
              <span>
                <strong>{t('grupos.soTesteAviso', { count: onlyTestCount })}</strong>{' '}
                {t('grupos.soTesteAvisoTexto')}
              </span>
              <button type="button" className="btn btn--sm" onClick={onShowTest}>
                <Monitor className="icon icon--sm" aria-hidden="true" />
                {t('grupos.verNoTeste')}
              </button>
            </div>
          ) : null}
          {groups.personal.length > 0 ? personalGroup : null}
        </>
      ) : (
        <>
          <div className="tgroup tgroup--pack">
            <Users className="icon" aria-hidden="true" />
            {t('grupos.pack')}
            <span className="tgroup__n">{groups.pack.length}</span>
          </div>
          {groups.pack.length > 0 ? (
            folderTree(PACK, packTree, t('grupos.packArvore'))
          ) : (
            <p className="ctree__note">{t('grupos.vazio')}</p>
          )}
          <div className="tgroup tgroup--test">
            <Monitor className="icon" aria-hidden="true" />
            {t('grupos.teste')}
            <span className="tgroup__n">{groups.test.length}</span>
            {groups.test.some((file) => file.bringable)
              ? moreButton(TEST_GROUP, t('grupos.teste'), {
                  kind: 'testGroup',
                  files: groups.test,
                })
              : null}
          </div>
          <p className="ctree__note">{t('grupos.testeNota')}</p>
          {groups.test.length > 0 ? folderTree(TEST, testTree, t('grupos.testeArvore')) : null}
          {personalGroup}
        </>
      )}
      {menu ? (
        <MenuAt
          open={menu.open}
          point={menu.point}
          labelledBy={idOf(menu.key, 'menu')}
          returnFocus={() => {
            const button = document.getElementById(idOf(menu.key, 'menu'));
            return rowOf(button) ?? button;
          }}
          onClose={() => {
            setMenu((current) => current && { ...current, open: false });
          }}
        >
          <TreeMenuItems target={menu.target} dirty={dirty} actions={actions} />
        </MenuAt>
      ) : null}
    </div>
  );
}
