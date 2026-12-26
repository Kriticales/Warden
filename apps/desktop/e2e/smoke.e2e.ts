/**
 * Fumaça (F0-06, critério 3): o app real abre com a moldura (barra do app, conteúdo, rodapé)
 * na tela inicial, Meus packs (P1-07); "Sobre o Warden", em Configurações, mostra a versão de
 * `app_info` e o aviso legal; a gaveta de Tarefas abre pelo rodapé (com o foco no título) e
 * fecha com Esc devolvendo o foco ao indicador, e o axe não acha violação séria nem crítica no
 * WebView real (aqui o contraste é medido de verdade). No Windows, a barra de título própria
 * (UI-01) aparece com os três botões e o maximizar alterna com Restaurar.
 *
 * Conta com o app já configurado pelo `settings.e2e.ts`, que roda antes (ordem alfabética dos
 * arquivos). Na CI, os dois precisam ficar na mesma fatia (ADR-0198).
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava capturas da janela nessa pasta.
 */
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { $, browser, expect } from '@wdio/globals';

import { seriousViolations } from './axe';

const SCREENSHOTS = process.env.WARDEN_E2E_SCREENSHOTS;

/** Versão do app: a do `package.json`, que acompanha a do workspace no `Cargo.toml`. */
const VERSION = (
  JSON.parse(readFileSync(join(import.meta.dirname, '..', 'package.json'), 'utf8')) as {
    version: string;
  }
).version;

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

describe('fumaça', () => {
  it('abre o app em Meus packs, com a moldura e a versão', async () => {
    const title = $('h1=Meus packs');
    await title.waitForDisplayed();
    await expect($('header.topbar')).toBeDisplayed();
    await expect($('main#conteudo')).toBeDisplayed();
    const indicator = $('[data-testid="tasks-indicator"]');
    await expect(indicator).toHaveText('Nenhuma tarefa em andamento');
    await expect($('footer.statusbar')).toHaveText(expect.stringContaining(`Warden ${VERSION}`));
    await screenshot('01-inicio');
  });

  it('no Windows, mostra a barra de título própria e maximiza e restaura', async () => {
    const isWindows = await browser.execute(() => navigator.userAgent.includes('Windows'));
    if (!isWindows) {
      await expect($('[data-testid="titlebar"]')).not.toBeExisting();
      return;
    }
    await expect($('[data-testid="titlebar"]')).toBeDisplayed();
    await expect($('[data-testid="titlebar"]')).toHaveText(expect.stringContaining('Warden'));
    await expect($('button[aria-label="Minimizar"]')).toBeDisplayed();
    await expect($('button[aria-label="Fechar"]')).toBeDisplayed();
    await $('button[aria-label="Maximizar"]').click();
    await $('button[aria-label="Restaurar"]').waitForDisplayed();
    await $('button[aria-label="Restaurar"]').click();
    await $('button[aria-label="Maximizar"]').waitForDisplayed();
  });

  it('abre e fecha a gaveta de Tarefas pelo rodapé, pelo teclado', async () => {
    const indicator = $('[data-testid="tasks-indicator"]');
    await indicator.click();
    const drawer = $('.drawer');
    await drawer.waitForDisplayed();
    await expect($('.drawer h2')).toHaveText('Tarefas');
    await expect($('.drawer h2')).toBeFocused();
    await expect(drawer).toHaveText(expect.stringContaining('Nenhuma tarefa ainda'));
    await screenshot('02-tarefas');
    await browser.keys('Escape');
    await drawer.waitForDisplayed({ reverse: true });
    await expect(indicator).toBeFocused();
  });

  it('mostra "Sobre o Warden", em Configurações, com a versão e o aviso legal', async () => {
    await $('header.topbar').$('a*=Configurações').click();
    await $('h1*=Geral').waitForDisplayed();
    await $('nav.sidenav').$('a*=Sobre o Warden').click();
    await $('h1*=Sobre o Warden').waitForDisplayed();
    await expect($('[data-testid="aviso-legal"]')).toHaveText(
      'NÃO É UM PRODUTO OFICIAL DO MINECRAFT. NÃO É APROVADO PELA MOJANG OU PELA MICROSOFT NEM ASSOCIADO A ELAS.',
    );
    await expect($('dl.about-kv')).toHaveText(expect.stringContaining(VERSION));
    await screenshot('03-sobre');
    await $('header.topbar').$('a*=Meus packs').click();
    await $('h1=Meus packs').waitForDisplayed();
  });

  it('em 1024 px (largura mínima do HANDOFF §5) nada estoura na horizontal', async () => {
    await browser.setWindowSize(1024, 700);
    await browser.pause(300);
    const overflow = await browser.execute(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBe(0);
    await $('h1=Meus packs').scrollIntoView();
    await screenshot('04-inicio-1024');
    await $('[data-testid="tasks-indicator"]').click();
    await $('.drawer').waitForDisplayed();
    await screenshot('05-tarefas-1024');
    await browser.keys('Escape');
    await $('.drawer').waitForDisplayed({ reverse: true });
  });

  it('não tem violação séria nem crítica do axe (com contraste real)', async () => {
    const violations = await seriousViolations();
    expect(violations.map((violation) => `${violation.id}: ${violation.help}`)).toEqual([]);
  });
});
