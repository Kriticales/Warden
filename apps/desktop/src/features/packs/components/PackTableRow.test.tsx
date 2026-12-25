import { screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import type { PackHealth, PackRow } from '../../../lib/ipc/bindings';
import { axePage } from '../../../test/axe';
import { mockBackend } from '../../../test/backend';
import { makePackRow } from '../../../test/factories';
import { renderApp } from '../../../test/render';

/** Abre Meus packs com estes packs e devolve como achar a linha de cada um. */
async function openList(rows: PackRow[], health: PackHealth[] = []) {
  mockBackend({ packs_list: () => rows, health_list: () => health });
  const { container } = renderApp('/packs');
  await screen.findByRole(
    'table',
    { name: 'Packs registrados neste computador' },
    { timeout: 5000 },
  );
  const rowOf = (name: string) => {
    const found = screen.getByText(name).closest('tr');
    if (!found) throw new Error(`sem linha para ${name}`);
    return found;
  };
  return { container, rowOf };
}

/** O selo com este texto, dentro da linha. */
function tagIn(row: HTMLElement, text: string): Element | null {
  return within(row).getByText(text).closest('.tag');
}

describe('linhas de Meus packs (ADR-0170)', () => {
  it('pasta não encontrada: selo, motivo e ações juntos, na mesma célula; o caminho fica sob o nome', async () => {
    const { container, rowOf } = await openList([
      makePackRow({
        name: 'Antigo Survival',
        path: 'D:/Packs/antigo-survival',
        status: 'folderMissing',
      }),
    ]);
    const row = rowOf('Antigo Survival');
    const [name, state] = within(row).getAllByRole('cell');
    if (!name || !state) throw new Error('células ausentes');
    expect(within(row).getAllByRole('cell')).toHaveLength(2);
    // Cortado com reticências na tela, o caminho inteiro continua no texto e na dica.
    expect(within(name).getByText('D:/Packs/antigo-survival').title).toBe(
      'D:/Packs/antigo-survival',
    );
    expect(tagIn(state, 'Pasta não encontrada')).not.toBeNull();
    expect(within(state).getByText('Foi movida ou apagada fora do Warden.')).toBeDefined();
    expect(
      within(state)
        .getAllByRole('button')
        .map((button) => button.textContent),
    ).toEqual(['Localizar…', 'Remover da lista']);
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('pack ilegível: o mesmo desenho, com Ver detalhes, Mostrar na pasta e Remover da lista', async () => {
    const { container, rowOf } = await openList([
      makePackRow({ name: 'Pack do Lucas', path: 'D:/Packs/lucas', status: 'invalidPack' }),
      // Sem nome para mostrar, o caminho é o nome e não se repete embaixo.
      makePackRow({ name: '', path: 'D:/Packs/sem-nome', status: 'invalidPack' }),
    ]);
    const row = rowOf('Pack do Lucas');
    expect(within(row).getByText('D:/Packs/lucas')).toBeDefined();
    const state = within(row).getAllByRole('cell')[1];
    if (!state) throw new Error('célula ausente');
    expect(tagIn(state, 'Não foi possível ler este pack')).not.toBeNull();
    expect(within(state).getByText('O pack.toml tem um erro ou não pôde ser lido.')).toBeDefined();
    expect(
      within(state)
        .getAllByRole('button')
        .map((button) => button.textContent),
    ).toEqual(['Ver detalhes', 'Mostrar na pasta', 'Remover da lista']);
    expect(within(rowOf('D:/Packs/sem-nome')).getAllByText('D:/Packs/sem-nome')).toHaveLength(1);
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('último teste e saúde: um selo por estado, sempre com ícone e palavra', async () => {
    const tests = [
      { name: 'Vale', lastTest: 'ok', word: 'Abriu normalmente' },
      { name: 'Cobre', lastTest: 'crashed', word: 'Travou' },
      { name: 'Puro', lastTest: null, word: 'Nunca testado' },
      { name: 'Outro', lastTest: 'novo-valor', word: 'Resultado desconhecido' },
    ];
    const bands = [
      { score: 97, band: 'great', word: 'Ótimo' },
      { score: 26, band: 'critical', word: 'Crítico' },
      { score: 61, band: 'attention', word: 'Atenção' },
      { score: 80, band: 'good', word: 'Bom' },
    ] as const;
    const rows = tests.map(({ name, lastTest }) => makePackRow({ name, lastTest }));
    const noData = makePackRow({ name: 'Novo' });
    const { container, rowOf } = await openList(
      [...rows, noData],
      rows.flatMap((row, index) => {
        const value = bands[index];
        return value ? [{ packId: row.id, health: { score: value.score, band: value.band } }] : [];
      }),
    );
    await waitFor(() => {
      expect(within(rowOf('Vale')).getByText('97')).toBeDefined();
    });
    tests.forEach(({ name, word }, index) => {
      const row = rowOf(name);
      expect(tagIn(row, word)?.querySelector('svg'), word).toBeTruthy();
      const band = bands[index]?.word ?? '';
      expect(tagIn(row, band)?.querySelector('svg'), band).toBeTruthy();
      // Na janela estreita só o ícone aparece: a palavra fica na dica.
      expect(tagIn(row, band)?.getAttribute('title')).toBe(band);
    });
    expect(tagIn(rowOf('Novo'), 'Sem dados')?.querySelector('svg')).toBeTruthy();
    expect(await axePage(container)).toHaveNoViolations();
  });

  it('nome e versões compridos: cortados na tela, inteiros na dica', async () => {
    const name = 'Um nome de pack bem comprido que não cabe na coluna da lista';
    const { rowOf } = await openList([
      makePackRow({ name, loaderVersion: '10.13.4.1614-1.7.10-universal' }),
    ]);
    const row = rowOf(name);
    expect(within(row).getByRole('button', { name }).title).toBe(name);
    const versions = 'Minecraft 1.20.1 · Forge 10.13.4.1614-1.7.10-universal';
    expect(within(row).getByText(versions).title).toBe(versions);
  });
});
