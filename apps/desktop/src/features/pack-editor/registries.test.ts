/**
 * Contrato dos pontos de extensão do pack aberto (várias tarefas futuras registram aqui):
 * seções do menu (`sections.ts`), botões do cabeçalho (`header/slots.ts`) e blocos dos
 * detalhes do item (`details/blocks.ts`).
 */
import { describe, expect, it } from 'vitest';

import { editor } from '../../i18n/pt-BR/editor';
import { detailBlocks, orderedBlocks, type DetailBlock } from './details/blocks';
import { headerSlots, slotsFor, type HeaderSlot } from './header/slots';
import { DEFAULT_SECTION, PACK_SECTIONS, sectionPage, sectionPages } from './sections';

const Nada = () => null;

describe('seções do pack (sections.ts)', () => {
  it('são exatamente as 6 da SPEC T05, na ordem, com o ✦ só na IA', () => {
    expect(PACK_SECTIONS.map((section) => section.id)).toEqual([
      'mods',
      'configs',
      'problemas',
      'ia',
      'historico',
      'exportar',
    ]);
    expect(PACK_SECTIONS.filter((section) => section.ai).map((section) => section.id)).toEqual([
      'ia',
    ]);
  });

  it('nomes e descrições seguem a ESTRUTURA §13', () => {
    const texts = PACK_SECTIONS.map((section) => editor.secoes[section.id]);
    expect(texts).toEqual([
      { nome: 'Mods', desc: 'Mods, resource packs e shaders' },
      { nome: 'Configs', desc: 'Arquivos de ajuste e scripts do pack' },
      { nome: 'Problemas', desc: 'Saúde do pack, problemas e travamentos' },
      { nome: 'Sensor Sculk', desc: 'Conversar com o Sculk sobre um problema do pack' },
      { nome: 'Histórico', desc: 'Versões salvas e publicação' },
      { nome: 'Exportar', desc: 'Gerar o pack para quem vai jogar' },
    ]);
  });

  it('o pack abre em Mods, que tem página e contador', () => {
    expect(DEFAULT_SECTION).toBe('mods');
    const mods = sectionPage('mods');
    expect(mods?.to).toBe('/packs/$packId/mods');
    expect(mods?.useCount).toBeTypeOf('function');
  });

  it('cada página registrada é de uma seção existente, uma por seção', () => {
    const ids = sectionPages.map((page) => page.section);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) {
      expect(PACK_SECTIONS.some((section) => section.id === id)).toBe(true);
    }
    expect(sectionPage('configs', [])).toBeUndefined();
  });
});

describe('cabeçalho do pack (header/slots.ts)', () => {
  it('a P1-08 registra Salvar versão e Testar (ações) e o aviso de higiene; a C-03, as mudanças do teste para revisar; a L-04, o aviso do pack mudado no teste; a V-03, os diálogos do Publicar versão', () => {
    expect(slotsFor('actions').map((slot) => slot.id)).toEqual(['save', 'test']);
    expect(slotsFor('alerts').map((slot) => slot.id)).toEqual([
      'hygiene',
      'capture-review',
      'test-pack-changed',
      'publish',
    ]);
    const ids = headerSlots.map((slot) => slot.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('ordena por `order` dentro do lugar', () => {
    const slots: HeaderSlot[] = [
      { id: 'c', placement: 'actions', order: 300, component: Nada },
      { id: 'a', placement: 'actions', order: 100, component: Nada },
      { id: 'x', placement: 'alerts', order: 50, component: Nada },
      { id: 'b', placement: 'actions', order: 200, component: Nada },
    ];
    expect(slotsFor('actions', slots).map((slot) => slot.id)).toEqual(['a', 'b', 'c']);
    expect(slotsFor('alerts', slots).map((slot) => slot.id)).toEqual(['x']);
  });
});

describe('detalhes do item (details/blocks.ts)', () => {
  it('blocos na ordem: a W-08 ocupa o topo, a D-07 o 500, a D-11 o 510, o raio-x (D-10) o 600, a P1-15 o 850 e a P1-14 o 900', () => {
    expect(orderedBlocks().map((block) => block.id)).toEqual([
      'cabecalho',
      'nota-e-grupos',
      'origem',
      'atualizacao',
      'descricao',
      'versao',
      'lado',
      'dependencias',
      'ver-no-grafo',
      'raio-x',
      'novidades',
      'trocar-versao',
      'mais-opcoes',
    ]);
    const orders = detailBlocks.map((block) => block.order);
    expect(orders.includes(500)).toBe(true);
    expect(orders.includes(600)).toBe(true);
    const ids = detailBlocks.map((block) => block.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('um bloco novo entra na posição dada por `order`', () => {
    const novo: DetailBlock = { id: 'novo', order: 700, component: Nada };
    expect(orderedBlocks([...detailBlocks, novo]).map((block) => block.id)).toEqual([
      'cabecalho',
      'nota-e-grupos',
      'origem',
      'atualizacao',
      'descricao',
      'versao',
      'lado',
      'dependencias',
      'ver-no-grafo',
      'raio-x',
      'novo',
      'novidades',
      'trocar-versao',
      'mais-opcoes',
    ]);
  });
});
