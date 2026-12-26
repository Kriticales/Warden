/**
 * Ajuda comum dos E2E: os passos que mais de um spec faz do mesmo jeito (publicar, parar o jogo,
 * exportar), tirados de `publish.e2e.ts`, `capture.e2e.ts` e `export.e2e.ts` para o fluxo
 * completo (`full-flow.e2e.ts`, A-03) usar os mesmos, sem cópia. Nenhum espera com pausa fixa:
 * cada um espera a condição real na tela.
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

import { $, $$, browser, expect } from '@wdio/globals';

import { replaceValue } from './fields';
import { dismissToasts } from './toasts';

/** Um diálogo pelo nome acessível (o título), quando ele aparece com o conteúdo pronto. */
export async function dialogNamed(title: string, ready: string, timeout = 60_000) {
  const dialog = $(`[role="dialog"]*=${ready}`);
  await browser.waitUntil(
    async () =>
      (await dialog.isExisting()) &&
      (await dialog.getText()).includes(title) &&
      (await dialog.getText()).includes(ready),
    { timeout, timeoutMsg: `diálogo "${title}" com "${ready}" não apareceu` },
  );
  return dialog;
}

/** Clica depois de fechar os avisos e de o alvo parar de mexer. */
export async function clickStable(element: ReturnType<typeof $>): Promise<void> {
  await dismissToasts();
  await element.waitForClickable({ timeout: 30_000 });
  await element.waitForStable({ timeout: 10_000 });
  await element.click();
}

/**
 * Espera a lista de Mods de um pack recém-aberto (enquanto ela carrega, o cabeçalho da seção é
 * outro elemento) e, se a pasta `pack` leva um `options.txt`, confere que a faixa das configs
 * pessoais (ADR-0067) já está na tela. A página só aparece quando a conferência da faixa já
 * respondeu (CA-T12-15), então aqui não se espera por ela: se a faixa ainda faltasse, chegaria
 * depois e empurraria a página para baixo, e um clique calculado antes poderia cair nela e se
 * perder. É a explicação provável dos cliques em Adicionar perdidos na CI (achado ci-e2e-1), não
 * reproduzida: se o clique voltar a se perder, procure outras causas também.
 */
export async function waitModsSettled(pack: string): Promise<void> {
  await $('h1=Mods').waitForDisplayed({ timeout: 30_000 });
  await $('tr.modrow').waitForDisplayed({ timeout: 30_000 });
  if (existsSync(join(pack, 'options.txt'))) {
    expect(await $('section.pack-migrate').isDisplayed()).toBe(true);
  }
}

/** Da página de Mods do pack aberto (a pasta `pack`), **Adicionar**, até a página abrir. */
export async function openAddPage(pack: string): Promise<void> {
  await waitModsSettled(pack);
  await clickStable($('a=Adicionar'));
  await $('h1=Adicionar ao pack').waitForDisplayed();
}

/** Abre uma seção do pack pela navegação lateral e espera o título dela. */
export async function openSection(name: string, heading: string): Promise<void> {
  await dismissToasts();
  await $('nav[aria-label="Seções do pack"]').$(`a*=${name}`).click();
  await $(`h1=${heading}`).waitForDisplayed({ timeout: 30_000 });
}

/** **Salvar versão** pelo cabeçalho do pack, marcada como versão final. */
export async function saveFinal(version: string): Promise<void> {
  await dismissToasts();
  await $('header.packhead').$('button*=Salvar versão').click();
  const dialog = $('[role="dialog"]*=Número da versão');
  await dialog.waitForDisplayed({ timeout: 60_000 });
  const number = dialog.$('input.input');
  await replaceValue(number, version);
  await dialog.$('label*=Marcar como versão final').click();
  const save = dialog.$(`button*=Salvar versão ${version}`);
  await save.waitForEnabled({ timeout: 30_000 });
  await save.click();
  await $(`[role="dialog"]*=Versão ${version} salva como versão final`).waitForDisplayed({
    timeout: 60_000,
  });
}

/** **Parar jogo** na tela do teste, confirmado, até o resultado "Encerrado por você". */
export async function stopGame(): Promise<void> {
  await dismissToasts();
  await $('main').$('button=Parar jogo').click();
  const dialog = $('[role="alertdialog"]');
  await dialog.waitForDisplayed();
  await dialog.$('button=Parar jogo').click();
  await $('h1*=Encerrado por você').waitForDisplayed({ timeout: 30_000 });
}

/** Espera um aviso (toast) com o texto; um aviso de falha encerra a espera e reprova. */
export async function waitToast(text: string): Promise<void> {
  let seen = '';
  await browser.waitUntil(
    async () => {
      seen = await browser.execute(() =>
        Array.from(document.querySelectorAll('.toast'))
          .map((toast) => toast.textContent)
          .join(' | '),
      );
      return seen.includes(text) || seen.includes('Não foi possível') || /falhou/i.test(seen);
    },
    { timeout: 60_000, timeoutMsg: `aviso "${text}" não apareceu (avisos: ${seen})` },
  );
  expect(seen).toContain(text);
}

/** **Exportar…** na seção Exportar, até o diálogo do resultado (um erro na tela reprova). */
export async function exportAndWait(): Promise<void> {
  await dismissToasts();
  await $('button=Exportar…').click();
  const dialog = $('[role="dialog"]*=Pack exportado');
  let error = '';
  await browser.waitUntil(
    async () => {
      if (await dialog.isExisting()) return true;
      const panel = $('main .alert--danger');
      if (await panel.isExisting()) error = await panel.getText();
      return error !== '';
    },
    { timeout: 120_000, timeoutMsg: 'a exportação não terminou' },
  );
  expect(error).toBe('');
}

/** Fecha o diálogo aberto pelo **Fechar** e espera ele sair. */
export async function closeDialog(): Promise<void> {
  await $('[role="dialog"]').$('button=Fechar').click();
  await $('[role="dialog"]').waitForExist({ reverse: true });
}

/** Os arquivos de uma pasta (caminhos com `/`), em ordem. */
export function listFiles(dir: string): string[] {
  const out: string[] = [];
  const walk = (current: string) => {
    for (const entry of readdirSync(current)) {
      const path = join(current, entry);
      if (statSync(path).isDirectory()) walk(path);
      else out.push(relative(dir, path).replaceAll('\\', '/'));
    }
  };
  walk(dir);
  return out.sort();
}

/** `pack.toml`, `index.toml` e os `file = "…"` do índice do pack. */
export function expectedFiles(pack: string): string[] {
  const index = readFileSync(join(pack, 'index.toml'), 'utf8');
  const files = [...index.matchAll(/^file = "([^"]+)"/gm)].map((match) => match[1] ?? '');
  return ['index.toml', 'pack.toml', ...files].sort();
}

/**
 * Etapa Loader do Criar pack: espera as listas de todos os loaders e a pré-seleção do
 * recomendado (a lista para de mudar) e escolhe `title` pelo título do cartão. Clicar enquanto
 * uma lista ainda carrega pode cair no cartão de cima, se a lista mudar entre achar o cartão e
 * clicar (achado do `full-flow` no Linux).
 */
export async function chooseLoader(title: string): Promise<void> {
  await $('fieldset[aria-busy="true"]').waitForExist({ reverse: true, timeout: 60_000 });
  await browser.waitUntil(
    async () => (await $$('fieldset input[type="radio"]:checked').length) === 1,
    { timeout: 30_000, timeoutMsg: 'o loader recomendado não veio marcado' },
  );
  const card = $(
    `//div[contains(@class,"choice--split")][.//span[@class="choice__title" and normalize-space()="${title}"]]`,
  );
  const label = card.$('span.choice__title');
  await label.waitForStable({ timeout: 10_000 });
  await label.click();
  await browser.waitUntil(() => card.$('input').isSelected(), {
    timeout: 15_000,
    timeoutMsg: `${title} não ficou marcado`,
  });
}

/** Muda a largura da janela e espera a página ficar com ela. */
export async function resizeTo(width: number): Promise<void> {
  await browser.setWindowSize(width, 860);
  await browser.waitUntil(
    async () => Math.abs((await browser.execute(() => window.innerWidth)) - width) <= 20,
    { timeout: 10_000, timeoutMsg: `a janela não chegou a ${String(width)} px de largura` },
  );
}

/** Uma coluna da tela e a menor largura com que ela ainda serve. */
export interface Column {
  selector: string;
  min: number;
}

/**
 * O que está errado nas colunas de uma tela, dadas da esquerda para a direita: a que não está na
 * tela, a mais estreita que o mínimo dela, a que passa da janela, a que fica por cima da anterior
 * e a que tem conteúdo mais largo que ela. Diz também se a janela rola para o lado. Lista vazia:
 * tudo cabe. Mede depois de as fontes carregarem.
 */
export async function columnProblems(columns: Column[]): Promise<string[]> {
  return browser.execute(async (wanted) => {
    await document.fonts.ready;
    const problems: string[] = [];
    const root = document.documentElement;
    const sideways = root.scrollWidth - root.clientWidth;
    if (sideways > 0) problems.push(`a janela rola ${String(sideways)} px para o lado`);
    let previousRight = 0;
    for (const { selector, min } of wanted) {
      const element = document.querySelector(selector);
      if (!element) {
        problems.push(`${selector}: não está na tela`);
        continue;
      }
      const box = element.getBoundingClientRect();
      if (box.width < min) {
        problems.push(`${selector}: ${String(box.width)} px, menos que ${String(min)}`);
      }
      if (box.right > window.innerWidth + 1) problems.push(`${selector}: passa da janela`);
      if (box.left < previousRight - 1) problems.push(`${selector}: por cima da anterior`);
      if (element.scrollWidth > element.clientWidth + 1) {
        problems.push(
          `${selector}: conteúdo de ${String(element.scrollWidth)} px em ${String(element.clientWidth)}`,
        );
      }
      previousRight = box.right;
    }
    return problems;
  }, columns);
}
