/**
 * O que o formulário de configs redesenha (f-configs-9): num arquivo com centenas de opções, a
 * busca no arquivo, uma edição e a chegada de dados iguais não refazem as linhas que não mudaram.
 * Conta os renders de cada linha, sem medir tempo de relógio.
 */
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import type {
  ConfigComparison,
  ConfigFileList,
  ConfigForm,
  FormEdit,
} from '../../../lib/ipc/bindings';
import { renderApp } from '../../../test/render';
import { editorBackend, overviewFromTree } from '../../pack-editor/testing';
import type * as Model from './model';
import { setEditorMode } from './model';

const rendered = vi.hoisted(() => [] as string[]);

// Cada render de `FieldRow` pede o nome do campo uma vez.
vi.mock('./model', async (original) => {
  const model = await original<typeof Model>();
  return {
    ...model,
    fieldName: (field: Parameters<typeof model.fieldName>[0]) => {
      rendered.push(field.key);
      return model.fieldName(field);
    },
  };
});

const FILE = 'config/sons.properties';
const KEYS = Array.from({ length: 500 }, (_, index) => `som_${String(index).padStart(3, '0')}`);
const TEXT = KEYS.map((key) => `${key} = true\n`).join('');

function formOf(text: string): ConfigForm {
  return {
    availability: { kind: 'ready' },
    items: text
      .trimEnd()
      .split('\n')
      .map((line, index) => {
        const [key = '', value = ''] = line.split(' = ');
        return {
          kind: 'field',
          path: [key],
          key,
          line: index + 1,
          value: { type: 'bool', value: value === 'true' },
          control: { type: 'toggle' },
          confidence: 'high',
          description: null,
          range: null,
          default: null,
          defaultState: 'unknown',
          outOfRange: false,
          label: null,
        };
      }),
  };
}

const TREE: ConfigFileList = {
  available: true,
  files: [{ path: FILE, size: 10, modifiedAtMs: 1, binary: false }],
  truncated: false,
};

/** A primeira chave está diferente entre o teste e o pack. */
const COMPARISON: ConfigComparison = {
  path: FILE,
  byKey: true,
  keys: [{ key: KEYS[0] ?? '', pack: 'false', test: 'true', perKey: true }],
  lines: 1,
  packText: TEXT.replace('true', 'false'),
  testText: TEXT,
};

async function openForm() {
  const { backend, url } = editorBackend({
    handlers: {
      config_overview: async (args) => {
        const overview = await overviewFromTree(() => TREE, args.packId);
        return {
          ...overview,
          files: overview.files.map((file) => ({ ...file, differs: true, differences: 1 })),
        };
      },
      config_compare: () => COMPARISON,
      config_read: () => ({
        path: FILE,
        text: TEXT,
        hash: 'h1',
        size: TEXT.length,
        lineEnding: 'lf',
        readOnly: null,
        modifiedAtMs: 1,
      }),
      config_form: (args) => formOf(args.text as string),
      config_form_apply: (args) => {
        const [edit] = args.edits as FormEdit[];
        const key = String(edit?.path[0]);
        return (args.text as string).replace(
          new RegExp(`^${key} = .*$`, 'm'),
          `${key} = ${String(edit?.value.value)}`,
        );
      },
    },
  });
  renderApp(`${url}/configs?origem=instancia&arquivo=${FILE}`);
  const form = await screen.findByRole('group', { name: `Campos de ${FILE}` });
  await waitFor(() => {
    expect(form.querySelectorAll('.cfgform__row--diff')).toHaveLength(1);
  });
  expect(form.querySelectorAll('.cfgform__row')).toHaveLength(KEYS.length);
  rendered.length = 0;
  return { backend, form, packId: url.split('/').at(-1) ?? '' };
}

/** O interruptor da chave, sem percorrer a árvore de acessibilidade de 500 linhas. */
function toggleOf(form: HTMLElement, key: string): HTMLElement {
  const control = form.querySelector<HTMLElement>(`[data-key="${key}"] [role="switch"]`);
  if (!control) throw new Error(`sem interruptor para ${key}`);
  return control;
}

beforeEach(() => {
  setEditorMode('form');
});
afterEach(() => {
  setEditorMode('text');
});

it('buscar no arquivo não redesenha as linhas que continuam na tela', async () => {
  const { form } = await openForm();
  const search = within(form).getByLabelText('Buscar neste arquivo');
  fireEvent.change(search, { target: { value: 'som' } });
  expect(rendered).toEqual([]);
  fireEvent.change(search, { target: { value: 'som_49' } });
  await waitFor(() => {
    expect(form.querySelectorAll('.cfgform__row')).toHaveLength(10);
  });
  expect(rendered).toEqual([]);
});

it('mudar um valor redesenha só a linha dele', async () => {
  const { backend, form } = await openForm();
  const changed = KEYS[250] ?? '';
  const toggle = toggleOf(form, changed);
  fireEvent.click(toggle);
  await waitFor(() => {
    expect(toggle.getAttribute('aria-checked')).toBe('false');
  });
  expect(backend.callsOf('config_form_apply')).toHaveLength(1);
  expect([...new Set(rendered)]).toEqual([changed]);
});

it('um dado relido sem mudança não redesenha nada, nem a linha diferente do pack', async () => {
  const { backend, form, packId } = await openForm();
  const reads = backend.callsOf('config_overview').length;
  // A página toda é refeita: a busca geral muda um estado dela.
  fireEvent.change(screen.getByLabelText('Buscar em todas as configs'), {
    target: { value: 'x' },
  });
  await act(async () => {
    await backend.emit('pack-changed', { packId, areas: [] });
  });
  await waitFor(() => {
    expect(backend.callsOf('config_overview').length).toBeGreaterThan(reads);
  });
  expect(form.isConnected).toBe(true);
  expect(rendered).toEqual([]);
});
