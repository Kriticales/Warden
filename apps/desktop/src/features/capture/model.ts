/**
 * O que a tela de "O que mudou durante o teste" guarda enquanto a pessoa escolhe e o que isso
 * vale agora.
 *
 * A captura é relida com a tela aberta (o pack pode mudar por fora ou depois de "Decidir
 * depois"), então a tela guarda só as escolhas da pessoa (`Choices`), cada uma com a versão do
 * pack em que foi feita. `resolveSelection` junta as escolhas com a captura atual, e é dela que
 * saem as marcações da tela, o contador do botão e o pedido: os três sempre dizem o mesmo.
 *
 * Sem escolha vale a pré-seleção da SPEC T15: configs do pack e chaves que já existiam marcadas;
 * o resto desmarcado; conflito em "Juntar as duas" quando dá, senão em "Manter a do pack".
 */
import type {
  CaptureApplyRequest,
  CaptureFileView,
  CaptureGroup,
  CaptureResolution,
  CaptureTexts,
  CaptureView,
  CapturedFile,
} from '../../lib/ipc/bindings';

/** O que a pessoa escolheu para um arquivo, e sobre qual versão do pack. */
export interface FileChoice {
  resolution: CaptureResolution;
  /** SHA-256 do arquivo do pack em que a escolha se baseou (`null`: não existia). */
  packSha256: string | null;
}

/** O que a pessoa escolheu para uma chave do `options.txt`. */
export interface OptionChoice {
  checked: boolean;
  /**
   * O valor da chave no pack, se é diferente do que o teste tinha no início ou mudou durante ele
   * (`null`: apagada; `undefined`: nenhum dos dois).
   */
  packValue: string | null | undefined;
}

/** Só o que a pessoa mexeu; o resto segue a pré-seleção da captura atual. */
export interface Choices {
  files: Readonly<Record<string, FileChoice>>;
  options: Readonly<Record<string, OptionChoice>>;
}

export const NO_CHOICES: Choices = { files: {}, options: {} };

/** O que vai acontecer com um arquivo (`keepPack`: nada vai para o pack). */
export interface FileSelection {
  resolution: CaptureResolution;
  /** A escolha da pessoa que deixou de valer porque o arquivo mudou no pack depois dela. */
  outdated: CaptureResolution | null;
}

/** As escolhas da pessoa aplicadas à captura atual. */
export interface Selection {
  /** Caminho → o que fazer (configs do pack, configs de mundo e arquivos criados). */
  files: Readonly<Record<string, FileSelection>>;
  /** Chave do `options.txt` → marcada. */
  options: Readonly<Record<string, boolean>>;
}

/** Os arquivos da captura separados como a tela os mostra. */
export interface Groups {
  conflicts: CaptureFileView[];
  byGroup: Record<CaptureGroup, CaptureFileView[]>;
  options: CaptureFileView | null;
}

/** Grupos com caixa de marcar (os outros só informam ou oferecem adicionar pelo Adicionar). */
const SELECTABLE: readonly CaptureGroup[] = ['packConfig', 'worldConfig', 'generated'];

/** Arquivo com as duas versões para escolher (o conflito do `options.txt` aparece em cada chave). */
export function isConflict(view: CaptureFileView): boolean {
  return (
    view.conflict !== null && (view.file.group === 'packConfig' || view.file.group === 'generated')
  );
}

/**
 * Se "Editar e combinar" é possível: o lado que existe no pack e no jogo tem de ser texto. Sem
 * isso o editor abriria vazio e gravaria um arquivo vazio no pack.
 */
export function canCombine(file: CapturedFile, texts: CaptureTexts): boolean {
  const packIsText = texts.packSha256 === null || texts.pack !== null;
  const gameIsText = file.afterSha256 === null || texts.instance !== null;
  return packIsText && gameIsText;
}

export function groupsOf(view: CaptureView): Groups {
  const byGroup: Record<CaptureGroup, CaptureFileView[]> = {
    packConfig: [],
    options: [],
    worldConfig: [],
    generated: [],
    mod: [],
    resource: [],
    datapack: [],
  };
  const conflicts: CaptureFileView[] = [];
  for (const file of view.files) {
    if (isConflict(file)) conflicts.push(file);
    else byGroup[file.file.group].push(file);
  }
  return { conflicts, byGroup, options: byGroup.options[0] ?? null };
}

/**
 * O valor no pack das chaves do `options.txt` em que ele é diferente do que o teste tinha no
 * início ou mudou durante o teste (`null`: apagada nele).
 */
export function packChangedKeys(
  options: CaptureFileView | null,
): ReadonlyMap<string, string | null> {
  return new Map(
    (options?.conflict?.packValues ?? []).map((value) => [value.key, value.after] as const),
  );
}

function defaultResolution(view: CaptureFileView): CaptureResolution {
  if (isConflict(view)) return { kind: view.conflict?.mergeable ? 'merge' : 'keepPack' };
  return { kind: view.file.selected ? 'take' : 'keepPack' };
}

/**
 * Escolha que grava no pack só vale para a versão do pack em que foi feita; "não trazer" vale
 * sempre, porque não sobrescreve nada.
 */
function resolveFile(view: CaptureFileView, choice: FileChoice | undefined): FileSelection {
  if (choice && (choice.resolution.kind === 'keepPack' || choice.packSha256 === view.packSha256)) {
    return { resolution: choice.resolution, outdated: null };
  }
  const resolution = defaultResolution(view);
  const changed = choice !== undefined && choice.resolution.kind !== resolution.kind;
  return { resolution, outdated: changed ? choice.resolution : null };
}

/** O que vale agora, com a captura atual e as escolhas da pessoa. */
export function resolveSelection(view: CaptureView, choices: Choices): Selection {
  const groups = groupsOf(view);
  const files: Record<string, FileSelection> = {};
  const selectable = [...groups.conflicts, ...SELECTABLE.flatMap((group) => groups.byGroup[group])];
  for (const file of selectable) {
    files[file.file.path] = resolveFile(file, choices.files[file.file.path]);
  }
  const changedInPack = packChangedKeys(groups.options);
  const options: Record<string, boolean> = {};
  for (const option of groups.options?.file.options ?? []) {
    const choice = choices.options[option.key];
    const packValue = changedInPack.get(option.key);
    options[option.key] =
      choice && (!choice.checked || choice.packValue === packValue)
        ? choice.checked
        : option.selected && packValue === undefined;
  }
  return { files, options };
}

/**
 * As escolhas depois de a pessoa decidir um arquivo. Um arquivo do pack só recebe uma versão:
 * trazer este desmarca os outros com o mesmo destino (a mesma config em outro mundo).
 */
export function chooseFile(
  view: CaptureView,
  choices: Choices,
  file: CaptureFileView,
  resolution: CaptureResolution,
  packSha256 = file.packSha256,
): Choices {
  const files: Record<string, FileChoice> = { ...choices.files };
  if (resolution.kind !== 'keepPack' && file.file.packPath !== null) {
    for (const other of view.files) {
      if (other.file.packPath === file.file.packPath) {
        files[other.file.path] = { resolution: { kind: 'keepPack' }, packSha256: other.packSha256 };
      }
    }
  }
  files[file.file.path] = { resolution, packSha256 };
  return { ...choices, files };
}

/** Quantas mudanças o pedido leva para o pack (cada arquivo e cada chave contam uma). */
export function requestCount(request: CaptureApplyRequest): number {
  return request.files.length + request.optionKeys.length;
}

/** O pedido de "Trazer selecionados para o pack". */
export function buildRequest(view: CaptureView, selection: Selection): CaptureApplyRequest {
  const groups = groupsOf(view);
  const files: CaptureApplyRequest['files'] = [];
  for (const file of view.files) {
    const path = file.file.path;
    const resolution = selection.files[path]?.resolution;
    if (resolution && resolution.kind !== 'keepPack') {
      files.push({ path, resolution, expectedPackSha256: file.packSha256 });
    }
  }
  const optionKeys = (groups.options?.file.options ?? [])
    .map((option) => option.key)
    .filter((key) => selection.options[key] === true);
  return {
    sessionId: view.sessionId,
    files,
    optionKeys,
    expectedOptionsSha256: groups.options?.packSha256 ?? null,
  };
}
