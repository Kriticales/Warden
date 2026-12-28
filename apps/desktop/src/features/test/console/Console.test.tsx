/**
 * Console do jogo (SPEC T13): linhas do Warden traduzidas e as do jogo como saíram, filtros,
 * cópia, pausa com contagem de linhas novas e virtualização com 50.000 linhas.
 */
import { act, fireEvent, screen, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { ConsoleLine } from '../../../lib/ipc/bindings';
import { axeComponent } from '../../../test/axe';
import { renderWithProviders } from '../../../test/render';
import { Console, type ConsoleProps } from './Console';

function gameLine(seq: number, overrides: Partial<ConsoleLine> = {}): ConsoleLine {
  return {
    seq,
    atMs: null,
    time: '19:53:26',
    level: 'info',
    logger: 'minecraft/Minecraft',
    thread: 'Render thread',
    text: `Linha ${String(seq)} do jogo`,
    params: {},
    origin: 'game',
    stream: 'stdout',
    ...overrides,
  };
}

function manyLines(count: number, from = 1): ConsoleLine[] {
  return Array.from({ length: count }, (_, i) => gameLine(from + i));
}

const wardenLine: ConsoleLine = {
  seq: 1,
  atMs: null,
  time: null,
  level: 'error',
  logger: null,
  thread: null,
  text: 'console.travou',
  params: { duracaoMs: '102000', codigo: '1' },
  origin: 'warden',
  stream: null,
};

/** Renderiza o console; `rerenderWith` troca as props sem remontar (como um lote novo). */
function renderConsole(props: Partial<ConsoleProps> = {}) {
  let update: (next: Partial<ConsoleProps>) => void = () => undefined;
  function Harness() {
    const [current, setCurrent] = useState<ConsoleProps>({ lines: [], state: 'live', ...props });
    update = (next) => {
      setCurrent((previous) => ({ ...previous, ...next }));
    };
    return <Console {...current} />;
  }
  const result = renderWithProviders(<Harness />);
  return {
    ...result,
    rerenderWith: (next: Partial<ConsoleProps>) => {
      act(() => {
        update(next);
      });
    },
  };
}

const theLog = () => screen.getByRole('log', { name: 'Console do jogo' });

/** O `seq` das linhas que estão no DOM, na ordem. */
const shownSeqs = () =>
  [...theLog().querySelectorAll<HTMLElement>('[data-seq]')].map((node) => Number(node.dataset.seq));

/** Rola o log até `top` px, como o navegador faz. */
function scrollLog(top: number) {
  const log = theLog();
  log.scrollTop = top;
  fireEvent.scroll(log);
}

/** O texto da mensagem da linha `seq`, que precisa estar no DOM. */
function messageText(seq: number): Node {
  const node = theLog().querySelector(`[data-seq="${String(seq)}"] .console__msg`)?.firstChild;
  if (!node) throw new Error(`a linha ${String(seq)} não está no DOM`);
  return node;
}

/** Seleciona de uma linha até outra, na direção em que o mouse foi arrastado. */
function select(anchorSeq: number, focusSeq: number) {
  document.getSelection()?.setBaseAndExtent(messageText(anchorSeq), 2, messageText(focusSeq), 5);
  fireEvent(document, new Event('selectionchange'));
}

/** Leva o fim da seleção até a linha `seq`, sem mexer em onde ela começou. */
function extendSelection(seq: number) {
  document.getSelection()?.extend(messageText(seq), 5);
  fireEvent(document, new Event('selectionchange'));
}

const lineText = (seq: number) =>
  `19:53:26 [INFO] [minecraft/Minecraft] Linha ${String(seq)} do jogo`;
const linesText = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => lineText(from + i)).join('\n');

/**
 * O jsdom não mede elementos (`offsetHeight` é 0). A lista virtualizada precisa da altura do
 * log (600 px nos testes) e da de cada linha medida (20 px).
 */
beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    if (this.classList.contains('console__log')) return 600;
    return this.classList.contains('console__line') ? 20 : 0;
  });
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.classList.contains('console__log') ? 1000 : 0;
  });
});

afterEach(() => {
  document.getSelection()?.removeAllRanges();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('Console', () => {
  it('mostra a linha do Warden traduzida e a do jogo como saiu, com acentos', () => {
    renderConsole({
      lines: [
        wardenLine,
        gameLine(2, { text: 'Gráficos avançados: ação não suportada', level: 'warn' }),
      ],
      state: 'ended',
    });
    const log = theLog();
    expect(log.getAttribute('aria-live')).toBe('off');
    expect(log.tabIndex).toBe(0);
    expect(
      within(log).getByText('O jogo fechou com o código 1 depois de 1 min 42 s.'),
    ).toBeDefined();
    const warden = within(log).getByText('WARDEN').closest('.console__line');
    expect(warden?.classList.contains('console__line--warden')).toBe(true);
    expect(within(log).getByText('Warden')).toBeDefined();
    const game = within(log).getByText('Gráficos avançados: ação não suportada');
    expect(game.closest('.console__line')?.classList.contains('console__line--warn')).toBe(true);
    expect(within(log).getByText('minecraft/Minecraft')).toBeDefined();
    expect(within(log).getByText('19:53:26')).toBeDefined();
  });

  it('sem linhas, explica; com filtro sem resultado, diz que não há linha', () => {
    const { rerenderWith } = renderConsole({ state: 'waiting' });
    expect(screen.getByText('Esperando o jogo abrir')).toBeDefined();
    expect(
      screen.getByText(
        'Nenhuma linha ainda. A saída do jogo aparece aqui assim que ele começar a abrir.',
      ),
    ).toBeDefined();
    rerenderWith({ lines: manyLines(3), state: 'live' });
    fireEvent.change(screen.getByRole('searchbox', { name: 'Buscar no console' }), {
      target: { value: 'creeper' },
    });
    expect(screen.getByText('Nenhuma linha com esse filtro.')).toBeDefined();
    expect(screen.getByText('0 de 3 linhas')).toBeDefined();
  });

  it('só permite pausar depois que a primeira linha chegou', () => {
    const { rerenderWith } = renderConsole();
    const pause = screen.getByRole('button', { name: 'Pausar rolagem' });
    expect(pause).toHaveProperty('disabled', true);
    fireEvent.click(pause);
    rerenderWith({ lines: manyLines(1) });
    expect(within(theLog()).getByText('Linha 1 do jogo')).toBeDefined();
    expect(pause).toHaveProperty('disabled', false);
  });

  it('acompanha o fim quando o log encolhe, respeitando o arraste e a pausa', () => {
    const observers = new Set<TestResizeObserver>();
    class TestResizeObserver implements ResizeObserver {
      constructor(readonly notify: ResizeObserverCallback) {}

      observe(element: Element) {
        if (element.getAttribute('role') === 'log') observers.add(this);
      }

      unobserve() {
        this.disconnect();
      }

      disconnect() {
        observers.delete(this);
      }
    }
    vi.stubGlobal('ResizeObserver', TestResizeObserver);
    renderConsole({ lines: manyLines(100) });
    const log = theLog();
    const scrollTo = vi.fn();
    let height = 600;
    Object.defineProperties(log, {
      clientHeight: { get: () => height },
      offsetHeight: { get: () => height },
      scrollHeight: { value: 2000 },
      scrollTo: { value: scrollTo },
    });
    const resize = (next: number) => {
      height = next;
      act(() => {
        for (const observer of observers) observer.notify([], observer);
      });
    };

    resize(500);
    expect(scrollTo).toHaveBeenLastCalledWith(expect.objectContaining({ top: 1500 }));
    scrollTo.mockClear();

    fireEvent.pointerDown(log);
    resize(450);
    expect(scrollTo).not.toHaveBeenCalled();
    fireEvent.pointerUp(window);

    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    resize(400);
    expect(scrollTo).not.toHaveBeenCalled();
  });

  it('filtra por nível e por busca, com a contagem', () => {
    renderConsole({
      lines: [
        gameLine(1, { text: 'Tudo certo' }),
        gameLine(2, { text: 'Textura faltando', level: 'warn' }),
        gameLine(3, { text: 'Falha no mixin', level: 'error', logger: 'mixin' }),
      ],
    });
    const log = theLog();
    const level = screen.getByRole('combobox', { name: 'Nível das linhas' });
    fireEvent.change(level, { target: { value: 'warn' } });
    expect(within(log).queryByText('Tudo certo')).toBeNull();
    expect(within(log).getByText('Textura faltando')).toBeDefined();
    expect(screen.getByText('2 de 3 linhas')).toBeDefined();
    fireEvent.change(level, { target: { value: 'error' } });
    expect(within(log).queryByText('Textura faltando')).toBeNull();
    expect(within(log).getByText('Falha no mixin')).toBeDefined();

    fireEvent.change(level, { target: { value: 'all' } });
    expect(screen.queryByText(/de 3 linhas/)).toBeNull();
    fireEvent.change(screen.getByRole('searchbox', { name: 'Buscar no console' }), {
      target: { value: 'TEXTURA' },
    });
    expect(within(log).queryByText('Tudo certo')).toBeNull();
    // O trecho buscado fica destacado.
    expect(within(log).getByText('Textura').tagName).toBe('MARK');
    expect(screen.getByText('1 de 3 linhas')).toBeDefined();
  });

  it('"Copiar tudo" copia todas as linhas, uma por linha', async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    renderConsole({
      lines: [
        gameLine(1, { text: 'Primeira' }),
        gameLine(2, { text: 'Segunda', level: 'warn', logger: 'fml' }),
        wardenLine,
      ],
      state: 'ended',
    });
    // O filtro não muda o que "Copiar tudo" leva.
    fireEvent.change(screen.getByRole('combobox', { name: 'Nível das linhas' }), {
      target: { value: 'error' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Copiar tudo' }));
    expect(writeText).toHaveBeenCalledWith(
      [
        '19:53:26 [INFO] [minecraft/Minecraft] Primeira',
        '19:53:26 [WARN] [fml] Segunda',
        '[WARDEN] [Warden] O jogo fechou com o código 1 depois de 1 min 42 s.',
      ].join('\n'),
    );
    expect(await screen.findByText('3 linhas copiadas.')).toBeDefined();
  });

  it('se copiar falhar, diz como copiar à mão', async () => {
    Object.assign(navigator, {
      clipboard: { writeText: () => Promise.reject(new Error('negado')) },
    });
    renderConsole({ lines: manyLines(2), state: 'ended' });
    fireEvent.click(screen.getByRole('button', { name: 'Copiar tudo' }));
    expect(
      await screen.findByText('Não foi possível copiar. Selecione o texto e use Ctrl+C.'),
    ).toBeDefined();
  });

  it('"Copiar seleção" só com texto selecionado no log; leva o trecho da mensagem', async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    renderConsole({ lines: [gameLine(1, { text: 'Erro ao carregar o mundo' })], state: 'ended' });
    const button = screen.getByRole('button', { name: 'Copiar seleção' });
    expect(button).toHaveProperty('disabled', true);

    const message = within(theLog()).getByText('Erro ao carregar o mundo');
    const textNode = message.firstChild;
    if (!textNode) throw new Error('mensagem sem texto');
    const range = document.createRange();
    range.setStart(textNode, 0);
    range.setEnd(textNode, 4);
    const selection = document.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
    fireEvent(document, new Event('selectionchange'));
    expect(button).toHaveProperty('disabled', false);

    fireEvent.click(button);
    expect(writeText).toHaveBeenCalledWith('Erro');
    expect(await screen.findByText('Seleção copiada.')).toBeDefined();
    selection?.removeAllRanges();
  });

  it('"Copiar seleção" leva o trecho inteiro, mesmo com o começo já fora da tela', () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    renderConsole({ lines: manyLines(1000), state: 'ended' });
    select(10, 12);
    scrollLog(5800);
    // Só as pontas da seleção ficam no DOM além do que está na tela.
    expect(shownSeqs().length).toBeLessThan(150);
    extendSelection(300);
    fireEvent.click(screen.getByRole('button', { name: 'Copiar seleção' }));
    expect(writeText).toHaveBeenCalledWith(linesText(10, 300));
  });

  it('Ctrl+C com a seleção feita de baixo para cima também leva o trecho inteiro', () => {
    renderConsole({ lines: manyLines(1000), state: 'ended' });
    scrollLog(5800);
    select(300, 299);
    scrollLog(0);
    extendSelection(10);
    const setData = vi.fn();
    fireEvent.copy(theLog(), { clipboardData: { setData } });
    expect(setData).toHaveBeenCalledWith('text/plain', linesText(10, 300));
  });

  it('se o começo da seleção já saiu do console, copia o que ainda existe dela', () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    const { rerenderWith } = renderConsole({ lines: manyLines(30) });
    select(5, 20);
    rerenderWith({ lines: manyLines(30, 11) });
    fireEvent(document, new Event('selectionchange'));
    fireEvent.click(screen.getByRole('button', { name: 'Copiar seleção' }));
    expect(writeText).toHaveBeenCalledWith(linesText(11, 20));
  });

  it('desfeita a seleção, as pontas dela deixam o DOM', () => {
    renderConsole({ lines: manyLines(1000), state: 'ended' });
    select(10, 12);
    scrollLog(5800);
    expect(shownSeqs()).toContain(10);
    document.getSelection()?.removeAllRanges();
    fireEvent(document, new Event('selectionchange'));
    expect(shownSeqs()).not.toContain(10);
    expect(screen.getByRole('button', { name: 'Copiar seleção' })).toHaveProperty('disabled', true);
  });

  it('pausado, conta as linhas novas; "Ir para o fim" retoma', () => {
    const first = manyLines(5);
    const { rerenderWith } = renderConsole({ lines: first });
    expect(screen.getByText('Ao vivo')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    expect(screen.getByText('Rolagem pausada')).toBeDefined();
    expect(screen.getByText('0 linha nova desde que você pausou.')).toBeDefined();

    rerenderWith({ lines: [...first, ...manyLines(3, 6)] });
    expect(screen.getByText('3 linhas novas desde que você pausou.')).toBeDefined();
    rerenderWith({ lines: [...first, ...manyLines(4, 6)] });
    expect(screen.getByText('4 linhas novas desde que você pausou.')).toBeDefined();

    fireEvent.click(screen.getByRole('button', { name: 'Ir para o fim' }));
    expect(screen.queryByText(/desde que você pausou/)).toBeNull();
    expect(screen.getByText('Ao vivo')).toBeDefined();
    expect(screen.getByRole('button', { name: 'Pausar rolagem' })).toBeDefined();
  });

  it('no teto de 50.000 linhas, a pausa segura o texto que está na tela', () => {
    const first = manyLines(50_000);
    const { rerenderWith } = renderConsole({ lines: first });
    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    const before = shownSeqs();
    expect(before.length).toBeGreaterThan(0);

    // No teto, cada lote tira do começo o mesmo tanto que entra no fim.
    const next = [...first.slice(500), ...manyLines(500, 50_001)];
    rerenderWith({ lines: next });
    expect(shownSeqs()).toEqual(before);
    expect(screen.getByText('500 linhas novas desde que você pausou.')).toBeDefined();

    // Retomar volta às linhas de agora.
    fireEvent.click(screen.getByRole('button', { name: 'Retomar rolagem' }));
    expect(shownSeqs()[0]).toBe(501);
  });

  it('com a rolagem pausada, o filtro e a contagem valem para o trecho parado; "Copiar tudo" leva as linhas de agora', () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    const first = manyLines(3);
    const { rerenderWith } = renderConsole({ lines: first });
    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    rerenderWith({ lines: [...first, gameLine(4, { level: 'error' })] });
    fireEvent.change(screen.getByRole('combobox', { name: 'Nível das linhas' }), {
      target: { value: 'error' },
    });
    expect(screen.getByText('0 de 3 linhas')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Copiar tudo' }));
    expect(writeText).toHaveBeenCalledWith(expect.stringContaining('Linha 4 do jogo'));
  });

  it('desenhar de novo sem linhas novas não percorre as 50.000 linhas', () => {
    let reads = 0;
    const lines = manyLines(50_000).map((line) => {
      const { seq } = line;
      return Object.defineProperty(line, 'seq', {
        get: () => {
          reads += 1;
          return seq;
        },
      });
    });
    renderConsole({ lines });
    reads = 0;
    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    expect(screen.getByText('Rolagem pausada')).toBeDefined();
    expect(reads).toBeLessThan(2_000);
  });

  it('rolar para cima com a roda pausa; "Retomar rolagem" também retoma', () => {
    renderConsole({ lines: manyLines(100) });
    const log = theLog();
    Object.defineProperty(log, 'scrollHeight', { configurable: true, value: 2000 });
    Object.defineProperty(log, 'clientHeight', { configurable: true, value: 600 });
    fireEvent.wheel(log, { deltaY: 120 });
    expect(screen.queryByText('Rolagem pausada')).toBeNull();
    fireEvent.wheel(log, { deltaY: -120 });
    expect(screen.getByText('Rolagem pausada')).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Retomar rolagem' }));
    expect(screen.getByText('Ao vivo')).toBeDefined();
    fireEvent.keyDown(log, { key: 'PageUp' });
    expect(screen.getByText('Rolagem pausada')).toBeDefined();
    fireEvent.keyDown(log, { key: 'End' });
    expect(screen.getByText('Ao vivo')).toBeDefined();
  });

  it('com 50.000 linhas, só algumas dezenas ficam no DOM', () => {
    renderConsole({ lines: manyLines(50_000), state: 'ended' });
    const rendered = theLog().querySelectorAll('.console__line').length;
    expect(rendered).toBeGreaterThan(0);
    expect(rendered).toBeLessThan(150);
  });

  it('com o jogo fechado, sem pausa; sem onSave, sem "Salvar em arquivo…"', () => {
    const { rerenderWith } = renderConsole({ lines: manyLines(2), state: 'ended' });
    expect(screen.getByText('Jogo fechado')).toBeDefined();
    expect(screen.queryByRole('button', { name: 'Pausar rolagem' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Salvar em arquivo/ })).toBeNull();

    const onSave = vi.fn();
    rerenderWith({ onSave });
    fireEvent.click(screen.getByRole('button', { name: 'Salvar em arquivo…' }));
    expect(onSave).toHaveBeenCalledOnce();
  });

  it('ao fechar o jogo pausado, a pausa some', () => {
    const { rerenderWith } = renderConsole({ lines: manyLines(3) });
    fireEvent.click(screen.getByRole('button', { name: 'Pausar rolagem' }));
    expect(screen.getByText('Rolagem pausada')).toBeDefined();
    rerenderWith({ state: 'ended' });
    expect(screen.getByText('Jogo fechado')).toBeDefined();
    expect(screen.queryByText(/desde que você pausou/)).toBeNull();
  });

  it('o rótulo muda o nome acessível', () => {
    renderConsole({ lines: manyLines(1), label: 'Console do servidor' });
    expect(screen.getByRole('region', { name: 'Console do servidor' })).toBeDefined();
    expect(screen.getByRole('log', { name: 'Console do servidor' })).toBeDefined();
  });

  it('sem violações de acessibilidade', async () => {
    const { container } = renderConsole({
      lines: [wardenLine, gameLine(2, { level: 'warn' })],
      onSave: () => undefined,
    });
    expect(await axeComponent(container)).toHaveNoViolations();
  });
});
