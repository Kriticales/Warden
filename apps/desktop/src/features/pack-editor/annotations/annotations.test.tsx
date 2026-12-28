/**
 * Notas e grupos na lista de Mods e nos detalhes (SPEC T31; CA-T31-03 e CA-T31-06), no app
 * inteiro, com um backend simulado que guarda as notas e os grupos entre as leituras.
 */
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import { EmptyArt } from '../../../components/common/PixelArt';
import type { Annotations } from '../../../lib/ipc/bindings';
import { axeComponent } from '../../../test/axe';
import { ipcError } from '../../../test/backend';
import { makeAppError } from '../../../test/factories';
import { renderApp } from '../../../test/render';
import { makeInventory, makeItem } from '../editor.fixtures';
import { editorBackend } from '../testing';

const EMBEDDIUM = makeItem({
  name: 'Embeddium',
  path: 'mods/embeddium.pw.toml',
  summary: 'Desenha o mundo mais rápido.',
});
const BACKPACKS = makeItem({
  name: 'Sophisticated Backpacks',
  path: 'mods/backpacks.pw.toml',
  summary: 'Mochilas com melhorias.',
});
const CORE = makeItem({ name: 'Sophisticated Core', path: 'mods/core.pw.toml' });
const ITEMS = [EMBEDDIUM, BACKPACKS, CORE];

const PERFORMANCE = { id: 'g-perf', name: 'Performance' };
const EXPLORATION = { id: 'g-expl', name: 'Exploração' };
const LIFE = { id: 'g-life', name: 'Qualidade de vida' };
const DECOR = { id: 'g-deco', name: 'Decoração' };

const NOTES: Annotations = {
  groups: [PERFORMANCE, LIFE, EXPLORATION, DECOR],
  items: {
    [EMBEDDIUM.path]: { note: 'Deixa o jogo mais leve', groups: [PERFORMANCE.id] },
    [BACKPACKS.path]: {
      note: 'Mochilas para as vilas',
      groups: [PERFORMANCE.id, LIFE.id, EXPLORATION.id],
    },
  },
  error: null,
  errorLine: null,
};

const EMPTY: Annotations = { groups: [], items: {}, error: null, errorLine: null };

/** O pack aberto em Mods, com as notas que os comandos mudam como o Rust muda. */
async function openMods(initial: Annotations = NOTES, handlers = {}) {
  let annotations = initial;
  const entry = (path: string) => annotations.items[path] ?? { note: '', groups: [] };
  const put = (path: string, value: { note?: string; groups?: string[] }) => {
    annotations = {
      ...annotations,
      items: { ...annotations.items, [path]: { ...entry(path), ...value } },
    };
  };
  const { backend, row, url } = editorBackend({
    handlers: {
      inventory_list: () => ({ ...makeInventory(ITEMS), annotations }),
      annotation_set_note: (args) => {
        put(String(args.path), { note: String(args.note) });
        return annotations;
      },
      groups_create: (args) => {
        const group = { id: `g-${String(annotations.groups.length)}`, name: String(args.name) };
        annotations = { ...annotations, groups: [...annotations.groups, group] };
        return annotations;
      },
      items_set_groups: (args) => {
        const id = String(args.id);
        for (const path of args.paths as string[]) {
          const others = (entry(path).groups ?? []).filter((group) => group !== id);
          put(path, { groups: args.checked ? [...others, id] : others });
        }
        return annotations;
      },
      ...handlers,
    },
  });
  renderApp(url);
  await screen.findByRole('button', { name: 'Embeddium' }, { timeout: 10_000 });
  return { backend, row, user: userEvent.setup() };
}

const search = () => screen.getByRole('searchbox', { name: /^Buscar no pack/ });
const table = (group: string) => screen.queryByRole('table', { name: `Itens do pack: ${group}` });
const rowNames = (group: string) =>
  Array.from(table(group)?.querySelectorAll('.modrow__title') ?? [], (name) => name.textContent);

type User = ReturnType<typeof userEvent.setup>;

async function groupByGroup(user: User) {
  await user.selectOptions(screen.getByRole('combobox', { name: 'Agrupar por' }), 'group');
}

describe('notas e grupos na lista de Mods', () => {
  it('CA-T31-06: a nota toma o lugar da descrição e a busca acha o que só está nela', async () => {
    const { user } = await openMods();
    const notes = screen.getAllByRole('note', { name: 'Nota' });
    expect(notes.map((note) => note.textContent)).toContain('Deixa o jogo mais leve');
    expect(screen.queryByText('Desenha o mundo mais rápido.')).toBeNull();
    // Até dois grupos ao lado do nome; o resto vira "+1", com os nomes para o leitor de tela.
    const row = screen.getByRole('button', { name: BACKPACKS.name }).closest('tr');
    expect(row?.textContent).toContain('+1');
    expect(row?.textContent).toContain('Exploração');
    expect(within(row ?? document.body).getByRole('group', { name: 'Grupos' })).toBeTruthy();

    await user.type(search(), 'vilas');
    expect(screen.getByRole('button', { name: BACKPACKS.name })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Embeddium' })).toBeNull();
  });

  it('CA-T31-03: por grupo, o mod em dois grupos aparece nos dois e conta uma vez', async () => {
    const { user } = await openMods();
    expect(screen.queryByRole('button', { name: 'Grupos do pack…' })).toBeNull();
    await groupByGroup(user);
    expect(search().getAttribute('aria-label')).toBe('Buscar no pack e nas notas');
    expect(screen.getByRole('button', { name: 'Grupos do pack…' })).toBeTruthy();
    expect(rowNames('Performance')).toEqual([EMBEDDIUM.name, BACKPACKS.name]);
    expect(rowNames('Exploração')).toEqual([BACKPACKS.name]);
    // "Sem grupo" começa recolhido.
    const none = screen.getByRole('button', { name: 'Sem grupo' });
    expect(none.getAttribute('aria-expanded')).toBe('false');

    const boxes = () =>
      screen.getAllByRole<HTMLInputElement>('checkbox', { name: `Selecionar ${BACKPACKS.name}` });
    const [first] = boxes();
    if (!first) throw new Error('sem a caixa do mod');
    await user.click(first);
    expect(boxes().map((box) => box.checked)).toEqual([true, true, true]);
    expect(screen.getByText('1 selecionado')).toBeTruthy();
  });

  it('CA-T31-03: o filtro Grupo mostra os sem grupo e avisa do grupo sem ninguém', async () => {
    const { user } = await openMods();
    await groupByGroup(user);
    const filter = screen.getByRole('combobox', { name: 'Grupo' });

    await user.selectOptions(filter, 'Grupo: sem grupo');
    expect(rowNames('Sem grupo')).toEqual([CORE.name]);
    expect(table('Performance')).toBeNull();

    await user.selectOptions(filter, `Grupo: ${DECOR.name}`);
    expect(screen.getByText('Nenhum mod no grupo Decoração.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Limpar filtro' }));
    expect(rowNames('Performance')).toHaveLength(2);
  });

  it('CA-T31-03: sem nenhum grupo, explica para que servem e cria o primeiro', async () => {
    const { backend, row, user } = await openMods(EMPTY);
    await groupByGroup(user);
    expect(screen.getByText('Nenhum grupo ainda')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Novo grupo' }));
    const dialog = await screen.findByRole('dialog', { name: 'Grupos do pack' });
    const name = within(dialog).getByRole('textbox', { name: 'Novo grupo' });
    const create = within(dialog).getByRole<HTMLButtonElement>('button', { name: 'Criar grupo' });
    expect(create.disabled).toBe(true);
    await user.type(name, '  Magia  ');
    await user.click(create);
    await waitFor(() => {
      expect(backend.callsOf('groups_create').map((call) => call.args)).toEqual([
        { packId: row.id, name: 'Magia' },
      ]);
    });
    expect(await within(dialog).findByText('0 mods')).toBeTruthy();
    // O mesmo nome, com outra caixa, não vale.
    await user.type(name, 'MAGIA');
    expect(create.disabled).toBe(true);
    expect(await axeComponent(dialog)).toHaveNoViolations();
  });

  it('CA-T31-03: "Pôr no grupo" marca vários sem fechar o menu', async () => {
    const { backend, row, user } = await openMods();
    await user.click(screen.getByRole('checkbox', { name: `Selecionar ${CORE.name}` }));
    await user.click(screen.getByRole('button', { name: 'Pôr no grupo' }));
    const menu = await screen.findByRole('menu');
    await user.click(within(menu).getByRole('menuitemcheckbox', { name: /Performance/ }));
    await waitFor(() => {
      expect(
        within(menu)
          .getByRole('menuitemcheckbox', { name: /Performance/ })
          .getAttribute('aria-checked'),
      ).toBe('true');
    });
    await user.click(within(menu).getByRole('menuitemcheckbox', { name: /Decoração/ }));
    await waitFor(() => {
      expect(backend.callsOf('items_set_groups').map((call) => call.args)).toEqual([
        { packId: row.id, paths: [CORE.path], id: PERFORMANCE.id, checked: true },
        { packId: row.id, paths: [CORE.path], id: DECOR.id, checked: true },
      ]);
    });
  });

  it('como no protótipo: o subtítulo da visão por grupo e os desenhos dos avisos vazios', async () => {
    const subtitle = /Agrupados pelos seus grupos; um mod em dois grupos aparece nos dois\./;
    const art = (title: string) =>
      screen.getByText(title).closest('.empty')?.querySelector('svg')?.innerHTML;
    const drawn = (glyph: 'plus' | 'search') =>
      render(<EmptyArt glyph={glyph} />).container.querySelector('svg')?.innerHTML;
    const { user } = await openMods({ ...EMPTY, groups: [DECOR] });
    expect(screen.queryByText(subtitle)).toBeNull();
    await groupByGroup(user);
    expect(screen.getByText(subtitle)).toBeTruthy();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Grupo' }), DECOR.id);
    expect(art('Nenhum mod no grupo Decoração.')).toBe(drawn('search'));
  });

  it('sem nenhum grupo, o aviso usa o desenho de criar', async () => {
    const { user } = await openMods(EMPTY);
    await groupByGroup(user);
    const art = screen.getByText('Nenhum grupo ainda').closest('.empty')?.querySelector('svg');
    const plus = render(<EmptyArt glyph="plus" />).container.querySelector('svg');
    expect(art?.innerHTML).toBe(plus?.innerHTML);
  });

  it('o "Pôr no grupo" só leva a etiqueta na barra de seleção, como no protótipo', async () => {
    const { user } = await openMods();
    const icons = (within_: HTMLElement) =>
      within(within_).getByRole('button', { name: 'Pôr no grupo' }).querySelectorAll('svg').length;
    await user.click(screen.getByRole('checkbox', { name: 'Selecionar Embeddium' }));
    expect(icons(screen.getByRole('region', { name: 'Ações para os selecionados' }))).toBe(2);
    await user.click(screen.getByRole('button', { name: 'Embeddium' }));
    const drawer = await screen.findByRole('dialog', { name: 'Detalhes do mod' });
    await within(drawer).findByRole('button', { name: 'Pôr no grupo' });
    expect(icons(drawer)).toBe(1);
  });

  it('arquivo ilegível: a lista funciona, com o aviso e o erro em "Ver detalhes"', async () => {
    const detail = '.warden/mods.toml: erro na linha 7';
    const { user } = await openMods({ ...EMPTY, error: detail, errorLine: 7 });
    expect(screen.getByText('Não foi possível ler as notas e os grupos do pack.')).toBeTruthy();
    expect(screen.getByText('A lista funciona sem eles.')).toBeTruthy();
    expect(screen.queryByRole('combobox', { name: 'Agrupar por' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Ver detalhes' }));
    expect(await screen.findByText(detail)).toBeTruthy();
  });
});

describe('bloco "Nota e grupos" nos detalhes', () => {
  async function openDetails(name: string, initial: Annotations = NOTES, handlers = {}) {
    const context = await openMods(initial, handlers);
    await context.user.click(screen.getByRole('button', { name }));
    const drawer = await screen.findByRole('dialog', { name: 'Detalhes do mod' });
    return { ...context, drawer };
  }

  const field = (drawer: HTMLElement) =>
    within(drawer).findByRole<HTMLTextAreaElement>('textbox', {
      name: 'Por que este mod está no pack?',
    });

  it('grava a nota ao sair do campo, numa linha só', async () => {
    const { backend, row, user, drawer } = await openDetails(CORE.name);
    const note = await field(drawer);
    await user.type(note, '  Base das mochilas{Enter}');
    await waitFor(() => {
      expect(backend.callsOf('annotation_set_note').map((call) => call.args)).toEqual([
        { packId: row.id, path: CORE.path, note: 'Base das mochilas' },
      ]);
    });
    expect(await within(drawer).findByText('Salvo no pack')).toBeTruthy();
    expect(note.value).toBe('Base das mochilas');
    expect(within(drawer).getByText('17 de 200', { exact: false })).toBeTruthy();
    expect(await axeComponent(drawer)).toHaveNoViolations();
  });

  it('fechar o painel com o campo aberto também grava', async () => {
    const { backend, user, drawer } = await openDetails(CORE.name);
    await user.type(await field(drawer), 'Base');
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(backend.callsOf('annotation_set_note').map((call) => call.args.note)).toEqual([
        'Base',
      ]);
    });
  });

  it('sair sem mudar nada não grava', async () => {
    const { backend, user, drawer } = await openDetails('Embeddium');
    await user.click(await field(drawer));
    await user.tab();
    expect(backend.callsOf('annotation_set_note')).toEqual([]);
  });

  it('desfazer a nota enquanto a anterior grava deixa gravado o que está no campo', async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const { backend, user, drawer } = await openDetails('Embeddium', NOTES, {
      annotation_set_note: async () => {
        await gate;
        return NOTES;
      },
    });
    const sent = () => backend.callsOf('annotation_set_note').map((call) => call.args.note);
    const note = await field(drawer);
    await user.clear(note);
    await user.type(note, 'Errada{Enter}');
    await waitFor(() => {
      expect(sent()).toEqual(['Errada']);
    });
    await user.clear(note);
    await user.type(note, 'Deixa o jogo mais leve{Enter}');
    release();
    await waitFor(() => {
      expect(sent()).toEqual(['Errada', 'Deixa o jogo mais leve']);
    });
  });

  it('gravação que falhou: sair do campo de novo não apaga o texto e tenta outra vez', async () => {
    const { backend, user, drawer } = await openDetails('Embeddium', NOTES, {
      annotation_set_note: () => ipcError(makeAppError({ domain: 'app', code: 'INTERNAL' })),
    });
    const sent = () => backend.callsOf('annotation_set_note').map((call) => call.args.note);
    const note = await field(drawer);
    await user.clear(note);
    await user.type(note, 'Texto novo');
    await user.tab();
    await waitFor(() => {
      expect(drawer.querySelector('.note .errpanel__details')).not.toBeNull();
    });
    await user.click(note);
    await user.tab();
    expect(note.value).toBe('Texto novo');
    await waitFor(() => {
      expect(sent()).toEqual(['Texto novo', 'Texto novo']);
    });
  });

  it('"Pôr no grupo" abre dentro do painel, marca e fecha com Esc sem fechar o painel', async () => {
    const { backend, row, user, drawer } = await openDetails(CORE.name);
    await user.click(await within(drawer).findByRole('button', { name: 'Pôr no grupo' }));
    const menu = await screen.findByRole('menu');
    await user.click(within(menu).getByRole('menuitemcheckbox', { name: /Performance/ }));
    await waitFor(() => {
      expect(backend.callsOf('items_set_groups').map((call) => call.args)).toEqual([
        { packId: row.id, paths: [CORE.path], id: PERFORMANCE.id, checked: true },
      ]);
    });
    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByRole('menu')).toBeNull();
    });
    expect(screen.getByRole('dialog', { name: 'Detalhes do mod' })).toBeTruthy();
  });

  it('o chip tira o mod do grupo', async () => {
    const { backend, row, user, drawer } = await openDetails('Embeddium');
    await user.click(
      await within(drawer).findByRole('button', { name: 'Tirar do grupo Performance' }),
    );
    await waitFor(() => {
      expect(backend.callsOf('items_set_groups').map((call) => call.args)).toEqual([
        { packId: row.id, paths: [EMBEDDIUM.path], id: PERFORMANCE.id, checked: false },
      ]);
    });
    expect(await within(drawer).findByText('Nenhum grupo')).toBeTruthy();
  });

  it('sem nota, mostra quem trouxe o mod', async () => {
    const link = (path: string, name: string) => ({ item: { path, name }, cycle: [] });
    const { drawer } = await openDetails(CORE.name, NOTES, {
      graph_why_in_pack: () => ({
        item: { path: CORE.path, name: CORE.name },
        why: {
          kind: 'requiredBy',
          chains: [[link(CORE.path, CORE.name), link(BACKPACKS.path, BACKPACKS.name)]],
        },
        cycle: [],
      }),
    });
    const hint = await waitFor(() => {
      const found = drawer.querySelector('.annot-why');
      expect(found).not.toBeNull();
      return found;
    });
    expect(hint?.textContent).toContain('Por que está no pack:');
    expect(hint?.textContent).toContain(BACKPACKS.name);
  });

  it('arquivo ilegível: diz a linha do erro e não deixa escrever', async () => {
    const { drawer } = await openDetails('Embeddium', {
      ...EMPTY,
      error: '.warden/mods.toml: erro na linha 7',
      errorLine: 7,
    });
    expect(await within(drawer).findByText(/tem um erro na linha 7/)).toBeTruthy();
    expect(within(drawer).queryByRole('textbox')).toBeNull();
  });
});
