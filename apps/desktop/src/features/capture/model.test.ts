import { describe, expect, it } from 'vitest';

import type { CaptureFileView } from '../../lib/ipc/bindings';
import { OPTIONS, SESSION, fileView, makeCapture } from './capture.fixtures';
import {
  NO_CHOICES,
  buildRequest,
  chooseFile,
  groupsOf,
  requestCount,
  resolveSelection,
  type Choices,
  type FileChoice,
} from './model';

describe('seleção da captura', () => {
  it('pré-seleção da SPEC T15 e o pedido só com o escolhido', () => {
    const view = makeCapture();
    const selection = resolveSelection(view, NO_CHOICES);
    expect(selection.files).toEqual({
      'config/sodium-options.json': { resolution: { kind: 'take' }, outdated: null },
      'saves/Mundo de teste/serverconfig/create-server.toml': {
        resolution: { kind: 'keepPack' },
        outdated: null,
      },
      'config/jade/plugins.json': { resolution: { kind: 'keepPack' }, outdated: null },
    });
    expect(selection.options).toEqual({ renderDistance: true, 'key_key.zoom': false });
    expect(requestCount(buildRequest(view, selection))).toBe(2);
    expect(buildRequest(view, selection)).toEqual({
      sessionId: SESSION,
      files: [
        {
          path: 'config/sodium-options.json',
          resolution: { kind: 'take' },
          expectedPackSha256: 'pack-config/sodium-options.json',
        },
      ],
      optionKeys: ['renderDistance'],
      expectedOptionsSha256: 'pack-options.txt',
    });
  });

  it('chave que também mudou no pack começa desmarcada; conflito sem junção começa no pack', () => {
    const view = makeCapture({
      files: [
        fileView({ path: 'config/a.toml' }, { conflict: { packValues: [], mergeable: false } }),
        {
          ...OPTIONS,
          conflict: {
            packValues: [{ key: 'renderDistance', before: '12', after: '10' }],
            mergeable: true,
          },
        },
      ],
    });
    const selection = resolveSelection(view, NO_CHOICES);
    expect(selection.options.renderDistance).toBe(false);
    expect(selection.files['config/a.toml']?.resolution).toEqual({ kind: 'keepPack' });
    expect(buildRequest(view, selection).files).toEqual([]);
  });

  it('config criada pelo jogo que também está no pack é conflito e começa em "Manter a do pack"', () => {
    const file = fileView(
      { path: 'config/novo.toml', group: 'generated', change: 'added', selected: false },
      { conflict: { packValues: [], mergeable: false } },
    );
    const view = makeCapture({ files: [file] });
    const groups = groupsOf(view);
    expect(groups.conflicts).toEqual([file]);
    expect(groups.byGroup.generated).toEqual([]);
    const selection = resolveSelection(view, NO_CHOICES);
    expect(selection.files).toEqual({
      'config/novo.toml': { resolution: { kind: 'keepPack' }, outdated: null },
    });
    expect(requestCount(buildRequest(view, selection))).toBe(0);
  });
});

describe('escolhas depois que o pack mudou', () => {
  const PATH = 'config/a.toml';
  const plain = (packSha256 = 'v1') => fileView({ path: PATH }, { packSha256 });
  const conflicted = (packSha256: string, mergeable = false) =>
    fileView({ path: PATH }, { packSha256, conflict: { packValues: [], mergeable } });
  const chosen = (kind: 'take' | 'keepPack', packSha256: string): FileChoice => ({
    resolution: { kind },
    packSha256,
  });
  const resolve = (file: CaptureFileView, choice?: FileChoice) => {
    const view = makeCapture({ files: [file] });
    const choices: Choices = { files: choice ? { [PATH]: choice } : {}, options: {} };
    const selection = resolveSelection(view, choices);
    return { ...selection.files[PATH], sent: buildRequest(view, selection).files };
  };

  it('arquivo marcado que passou a conflito nunca vai como "Usar a do jogo"', () => {
    for (const choice of [undefined, chosen('take', 'v1')]) {
      expect(resolve(plain(), choice).sent).toHaveLength(1);
      const after = resolve(conflicted('v2'), choice);
      expect(after.resolution).toEqual({ kind: 'keepPack' });
      expect(after.outdated).toEqual(choice ? { kind: 'take' } : null);
      expect(after.sent).toEqual([]);
    }
  });

  it('conflito que dá para juntar vai como "Juntar as duas", com a versão nova do pack', () => {
    expect(resolve(conflicted('v2', true)).sent).toEqual([
      { path: PATH, resolution: { kind: 'merge' }, expectedPackSha256: 'v2' },
    ]);
  });

  it('desmarcado continua fora do pedido, mesmo se virar um conflito que dá para juntar', () => {
    const after = resolve(conflicted('v2', true), chosen('keepPack', 'v1'));
    expect(after).toEqual({ resolution: { kind: 'keepPack' }, outdated: null, sent: [] });
  });

  it('"Usar a do jogo" só vale para a versão do pack que a pessoa viu', () => {
    expect(resolve(conflicted('v2'), chosen('take', 'v2')).sent).toHaveLength(1);
    expect(resolve(conflicted('v3'), chosen('take', 'v2')).sent).toEqual([]);
  });

  it('arquivo criado pelos mods, marcado, sai do pedido se o do pack mudar', () => {
    const file = (packSha256: string | null) =>
      fileView({ path: PATH, group: 'generated', selected: false }, { packSha256 });
    const choice: FileChoice = { resolution: { kind: 'take' }, packSha256: null };
    expect(resolve(file(null), choice).sent).toHaveLength(1);
    expect(resolve(file('v2'), choice)).toEqual({
      resolution: { kind: 'keepPack' },
      outdated: { kind: 'take' },
      sent: [],
    });
  });

  it('chave do options.txt marcada só vale para o valor do pack que a pessoa viu', () => {
    const view = (packValue?: string | null) =>
      makeCapture({
        files: [
          {
            ...OPTIONS,
            conflict:
              packValue === undefined
                ? null
                : {
                    packValues: [{ key: 'renderDistance', before: '12', after: packValue }],
                    mergeable: true,
                  },
          },
        ],
      });
    const keys = (packValue: string | null | undefined, choices: Choices) => {
      const current = view(packValue);
      return buildRequest(current, resolveSelection(current, choices)).optionKeys;
    };
    const marked = (packValue: string | null | undefined): Choices => ({
      files: {},
      options: { renderDistance: { checked: true, packValue } },
    });
    expect(keys(undefined, NO_CHOICES)).toEqual(['renderDistance']);
    expect(keys('10', NO_CHOICES)).toEqual([]);
    expect(keys('10', marked(undefined))).toEqual([]);
    expect(keys('10', marked('10'))).toEqual(['renderDistance']);
    expect(keys('8', marked('10'))).toEqual([]);
    // Apagada no pack é diferente de não ter mudado e de ter ficado vazia.
    expect(keys(null, NO_CHOICES)).toEqual([]);
    expect(keys(null, marked(undefined))).toEqual([]);
    expect(keys(null, marked(''))).toEqual([]);
    expect(keys(null, marked(null))).toEqual(['renderDistance']);
  });
});

describe('dois arquivos com o mesmo destino no pack', () => {
  const PACK_PATH = 'defaultconfigs/x.toml';
  const world = (name: string) =>
    fileView({
      path: `saves/${name}/serverconfig/x.toml`,
      group: 'worldConfig',
      selected: false,
      packPath: PACK_PATH,
      managed: false,
    });
  const [a, b] = [world('A'), world('B')];
  const sent = (view: ReturnType<typeof makeCapture>, choices: Choices) =>
    buildRequest(view, resolveSelection(view, choices)).files.map((file) => file.path);

  it('marcar a config de um mundo desmarca a do outro, e desmarcar não mexe na outra', () => {
    const other = fileView({ path: 'config/outra.toml' });
    const view = makeCapture({ files: [a, b, other] });
    let choices = chooseFile(view, NO_CHOICES, a, { kind: 'take' });
    expect(sent(view, choices)).toEqual([a.file.path, other.file.path]);
    choices = chooseFile(view, choices, b, { kind: 'take' });
    expect(sent(view, choices)).toEqual([b.file.path, other.file.path]);
    choices = chooseFile(view, choices, a, { kind: 'keepPack' });
    expect(sent(view, choices)).toEqual([b.file.path, other.file.path]);
  });

  it('vale também para a config do pack em conflito que tem o mesmo destino', () => {
    const conflict = fileView(
      { path: PACK_PATH },
      { conflict: { packValues: [], mergeable: true } },
    );
    const view = makeCapture({ files: [conflict, a] });
    // Pré-seleção: "Juntar as duas".
    expect(sent(view, NO_CHOICES)).toEqual([PACK_PATH]);
    const taken = chooseFile(view, NO_CHOICES, a, { kind: 'take' });
    expect(sent(view, taken)).toEqual([a.file.path]);
    const merged = chooseFile(view, taken, conflict, { kind: 'merge' });
    expect(sent(view, merged)).toEqual([PACK_PATH]);
  });
});
