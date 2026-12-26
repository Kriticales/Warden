/**
 * Modelo da seção Configs com as três origens (SPEC T12; ADR-0067; esboço aprovado
 * `design/bug-01/configs.html`, opção 1 com o "Comparar" da opção 3). Funções puras, sem IPC.
 *
 * - O seletor **Do pack | Do teste local | Comparar** ([`View`]) mora na URL (`origem`).
 * - A lista juntada (`config_overview`) cai em três grupos: **No pack**, **Só no teste** e
 *   **Só neste computador** ([`groupFiles`]).
 * - Os filtros "Mudou do padrão" e "Diferente do pack" são botões ([`filterFiles`]).
 */
import type { ConfigOrigin, PlacedConfig } from '../../../lib/ipc/bindings';

/** O que a seção mostra. */
export type View = 'pack' | 'test' | 'compare';

/** O valor de `origem` na URL. */
export type OriginParam = 'pack' | 'instancia' | 'comparar';

/**
 * A vista pela URL. Sem `origem`: com um arquivo pedido (Problemas e "Abrir a config" levam a
 * uma config do pack), o pack; sem arquivo, o teste local quando a instância existe (é lá que
 * os mods criam as configs); antes do primeiro teste, o pack.
 */
export function viewOf(
  param: OriginParam | undefined,
  testAvailable: boolean,
  withFile = false,
): View {
  if (param === 'pack') return 'pack';
  if (param === 'instancia') return 'test';
  if (param === 'comparar') return 'compare';
  return testAvailable && !withFile ? 'test' : 'pack';
}

export function paramOf(view: View): OriginParam {
  return view === 'pack' ? 'pack' : view === 'test' ? 'instancia' : 'comparar';
}

/** Prefixos das chaves das pastas abertas (a mesma pasta abre separada em cada grupo). */
export const PACK = 'p:';
export const TEST = 't:';

/**
 * As pastas abertas mais as que levam ao arquivo, no grupo dele. Sem `place` (a lista ainda não
 * chegou), nos dois grupos de pastas; as preferências pessoais são uma lista sem pastas.
 */
export function openPathTo(
  open: ReadonlySet<string>,
  path: string,
  place: PlacedConfig['place'] | undefined,
): ReadonlySet<string> {
  const prefixes =
    place === 'pack' ? [PACK] : place === 'test' ? [TEST] : place ? [] : [PACK, TEST];
  const next = new Set(open);
  const parts = path.split('/').slice(0, -1);
  for (let index = 1; index <= parts.length; index += 1) {
    const dir = parts.slice(0, index).join('/');
    for (const prefix of prefixes) next.add(`${prefix}${dir}`);
  }
  return next;
}

/** Pastas abertas no começo: `config/` e as que levam ao arquivo escolhido. */
export function initiallyOpen(selected: string | null): ReadonlySet<string> {
  const open = new Set<string>([`${PACK}config`, `${TEST}config`]);
  return selected ? openPathTo(open, selected, undefined) : open;
}

/**
 * Config pessoal que não há de onde o editor ler. Ou só tem a cópia guardada nos dados do Warden
 * (saiu do pack e volta para o teste local no próximo teste), ou só a lista do pack a mostra
 * (`packOnly`) e ela não está nele: mesmo no teste, o Warden não a abre.
 */
export function hasNoEditor(file: PlacedConfig | undefined): boolean {
  return file !== undefined && !file.inPack && (!file.inTest || file.packOnly);
}

/**
 * Se a tela oferece **Marcar como pessoal**: só onde dá para desfazer. O que está no pack e não pode
 * sair dele (`removable`) sumiria da lista. O comando recusa pela mesma regra.
 */
export function canMarkPersonal(file: PlacedConfig): boolean {
  return file.place === 'test' || (file.place === 'pack' && file.removable);
}

/** De onde o editor lê o arquivo na vista: o pack, ou o teste quando o arquivo existe lá. */
export function editorOrigin(view: View, file: PlacedConfig | undefined): ConfigOrigin {
  if (view === 'pack' || !file) return 'pack';
  return file.inTest ? 'instance' : 'pack';
}

/**
 * O que a vista mostra para o arquivo: o editor, pela origem de onde ele lê, ou os dois lados do
 * Comparar. `null`: não dá para saber (o arquivo não está na lista, ou ela ainda não chegou),
 * a vista não abre arquivo nenhum (sem teste local) ou não há de onde ler ([`hasNoEditor`]).
 */
export function paneOf(
  view: View,
  file: PlacedConfig | undefined,
  testAvailable: boolean,
): ConfigOrigin | 'sideBySide' | null {
  if (!file || hasNoEditor(file) || (view !== 'pack' && !testAvailable)) return null;
  if (view === 'compare' && file.place === 'pack' && file.inTest) return 'sideBySide';
  return editorOrigin(view, file);
}

/** Os três grupos da árvore. */
export interface Groups {
  /** No pack: vai para os jogadores. */
  pack: PlacedConfig[];
  /** Só no teste: o jogo criou e ninguém trouxe. */
  test: PlacedConfig[];
  /** Só neste computador: preferências pessoais. */
  personal: PlacedConfig[];
}

/**
 * Os grupos da vista. "Do pack" mostra só o que vai para os jogadores (o que está no pack e não
 * é pessoal) e, enquanto não há teste local, também as pessoais: sem ele, não há outra vista onde
 * vê-las (ADR-0171). O teste e o Comparar mostram os três grupos, com as pessoais que existem no
 * teste, as que só têm a cópia guardada, as que só a lista do pack mostraria e as que ainda estão
 * no pack, à espera da migração.
 */
export function groupFiles(
  files: readonly PlacedConfig[],
  view: View,
  testAvailable: boolean,
): Groups {
  const groups: Groups = { pack: [], test: [], personal: [] };
  for (const file of files) {
    if (file.place === 'pack') {
      groups.pack.push(file);
    } else if (file.place === 'test') {
      if (view !== 'pack') groups.test.push(file);
    } else if (view !== 'pack' || !testAvailable) {
      groups.personal.push(file);
    }
  }
  return groups;
}

export interface Filters {
  /** Caminhos com alguma chave diferente do padrão ("Mudou do padrão"); `null` = desligado. */
  changed: ReadonlySet<string> | null;
  /** "Diferente do pack". */
  differs: boolean;
}

/** Os arquivos que passam nos filtros ligados. */
export function filterFiles(files: readonly PlacedConfig[], filters: Filters): PlacedConfig[] {
  return files.filter(
    (file) =>
      (filters.changed === null || filters.changed.has(file.path)) &&
      (!filters.differs || file.differs),
  );
}

/** Quantos arquivos o teste tem diferentes do pack. */
export function differingCount(files: readonly PlacedConfig[]): number {
  return files.filter((file) => file.place === 'pack' && file.differs).length;
}

/** Nomes amigáveis das preferências pessoais conhecidas (chave de `configs.pessoal.nomes`). */
const FRIENDLY: Record<string, 'opcoes' | 'optifine' | 'shaders' | 'minimapa' | 'mapa'> = {
  'options.txt': 'opcoes',
  'optionsof.txt': 'optifine',
  'optionsshaders.txt': 'shaders',
  'config/xaerominimap.txt': 'minimapa',
  'config/xaeroworldmap.txt': 'mapa',
};

export function friendlyKey(
  path: string,
): 'opcoes' | 'optifine' | 'shaders' | 'minimapa' | 'mapa' | null {
  return FRIENDLY[path.toLowerCase()] ?? null;
}

/** O arquivo da lista pelo caminho. */
export function byPath(
  files: readonly PlacedConfig[] | undefined,
  path: string | null,
): PlacedConfig | undefined {
  if (!files || path === null) return undefined;
  return files.find((file) => file.path === path);
}
