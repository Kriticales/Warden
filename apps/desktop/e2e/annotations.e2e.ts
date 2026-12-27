/**
 * Notas e grupos dos mods no app real (W-08; SPEC T31), com o packwiz e o git de verdade, sobre
 * o pack que o packwiz real gerou para o Fabric 1.21.1.
 *
 * - CA-T31-01: a nota e o grupo gravam só em `.warden/mods.toml`; o `.pw.toml` não muda e o
 *   `index.toml` (que o app atualiza pelo packwiz) não lista o arquivo.
 * - CA-T31-04: com a caixa marcada no Salvar versão, o `CHANGELOG.md` traz a nota.
 * - CA-T31-05: mudar a nota aparece como "Notas e grupos" nas alterações não salvas, e "Voltar
 *   para esta versão" restaura o arquivo daquela versão.
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as capturas das telas.
 */
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { $, browser, expect } from '@wdio/globals';

import { seriousViolationSummaries } from './axe';
import { replaceValue } from './fields';
import { openOrImport } from './open-or-import';
import { dismissToasts } from './toasts';

const SCREENSHOTS = process.env.WARDEN_E2E_SCREENSHOTS;

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} ausente: rode pelo wdio.conf.ts`);
  return value;
}

const DATA_ROOT = env('WARDEN_E2E_DATA_ROOT');
const PICK_FILE = env('WARDEN_E2E_PICK_FOLDER');
const FIXTURE = join(
  import.meta.dirname,
  '..',
  '..',
  '..',
  'crates',
  'warden-packwiz',
  'tests',
  'fixtures',
  'packwiz-output',
  'fabric-1.21.1',
);
const PACK = join(DATA_ROOT, 'fora', 'pack-notas');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');
const REGISTRY_FILE = join(DATA_ROOT, 'config', 'packs.json');

const NOTE = 'Deixa o jogo mais leve em PCs fracos';

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await dismissToasts();
  // O WebKitGTK na tela virtual demora a pintar: sem a pausa, a captura sai um quadro atrás.
  await browser.pause(800);
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

const read = (path: string) => readFileSync(join(PACK, path), 'utf8');
const notesFile = () => read('.warden/mods.toml');

function git(...args: string[]): string {
  return execFileSync('git', ['-C', PACK, ...args], { encoding: 'utf8' }).trim();
}

async function openSection(name: string, heading: string): Promise<void> {
  await dismissToasts();
  await $('nav[aria-label="Seções do pack"]').$(`a*=${name}`).click();
  await $(`h1=${heading}`).waitForDisplayed({ timeout: 30_000 });
}

async function openDetails(name: string): Promise<void> {
  await dismissToasts();
  await $(`button.modrow__title=${name}`).click();
  await $('[role="dialog"] .note').waitForDisplayed({ timeout: 30_000 });
}

/** Abre o "Pôr no grupo" dos detalhes e espera o menu (um portal, fora do painel). */
async function openPicker(): Promise<void> {
  await dismissToasts();
  await $('[role="dialog"] .note').$('button*=Pôr no grupo').click();
  await $('[role="menu"]').waitForDisplayed({ timeout: 10_000 });
}

async function closeDrawer(): Promise<void> {
  // Pelo botão, e não pelo Esc: toda gravação no pack mostra o aviso "Concluída", que pode chegar
  // a qualquer momento e ficar com o Esc.
  await dismissToasts();
  await $('[role="dialog"] .drawer__head button').click();
  await $('[role="dialog"]').waitForExist({ reverse: true });
}

/** Espera o arquivo das notas conter o texto (a gravação é assíncrona). */
async function waitNotes(text: string): Promise<void> {
  let seen = '';
  await browser.waitUntil(
    () => {
      try {
        seen = notesFile();
      } catch {
        seen = '';
      }
      return seen.includes(text);
    },
    { timeout: 30_000, timeoutMsg: `.warden/mods.toml sem "${text}": ${seen}` },
  );
}

describe('Notas e grupos (W-08; T31)', () => {
  let sodium = '';
  let notesAt100 = '';

  before(async () => {
    rmSync(PACK, { recursive: true, force: true });
    mkdirSync(join(DATA_ROOT, 'fora'), { recursive: true });
    cpSync(FIXTURE, PACK, { recursive: true });
    writeFileSync(PICK_FILE, '');
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(REGISTRY_FILE, { force: true });
    rmSync(PACK, { recursive: true, force: true });
  });

  it('CA-T31-01: a nota grava só em .warden/mods.toml; axe', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    writeFileSync(PICK_FILE, PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    await $('button=Abrir pack').click();
    await $('h1=Mods').waitForDisplayed({ timeout: 60_000 });
    sodium = read('mods/sodium.pw.toml');

    await openDetails('Sodium');
    const field = $('[role="dialog"] textarea');
    await field.click();
    await field.addValue(NOTE);
    expect(await seriousViolationSummaries()).toEqual([]);
    await browser.keys(['Tab']);
    await waitNotes(NOTE);
    await expect($('[role="dialog"] .note__saved')).toHaveText(
      expect.stringContaining('Salvo no pack'),
    );
    expect(notesFile()).toContain('[items."mods/sodium.pw.toml"]');
    expect(read('mods/sodium.pw.toml')).toBe(sodium);
    expect(read('index.toml')).not.toContain('.warden');
    await screenshot('80-nota');
    await closeDrawer();
    // `textContent`: o WebKitWebDriver não devolve pelo `getText()` o texto cortado com "…".
    await expect($('tr[data-path="mods/sodium.pw.toml"] .modrow__note')).toHaveElementProperty(
      'textContent',
      expect.stringContaining(NOTE),
    );
  });

  it('cria um grupo, põe o mod nele e agrupa a lista por grupo; axe', async () => {
    await openDetails('Sodium');
    await openPicker();
    await $('[role="menuitem"]*=Novo grupo').click();
    const groups = $('[role="dialog"]*=Grupos do pack');
    await groups.waitForDisplayed();
    await groups.$('input.input').setValue('Desempenho');
    await groups.$('button*=Criar grupo').click();
    await waitNotes('name = "Desempenho"');
    await screenshot('81-grupos-do-pack');
    await groups.$('button=Fechar').click();
    await groups.waitForExist({ reverse: true });

    await openPicker();
    const item = $('[role="menuitemcheckbox"]*=Desempenho');
    await item.click();
    await expect(item).toHaveAttribute('aria-checked', 'true');
    await screenshot('82-por-no-grupo');
    await dismissToasts();
    await browser.keys(['Escape']);
    await $('[role="menu"]').waitForExist({ reverse: true });
    await expect($('[role="dialog"] .note__chips')).toHaveText(
      expect.stringContaining('Desempenho'),
    );
    await closeDrawer();

    await $('select[aria-label="Agrupar por"]').selectByAttribute('value', 'group');
    const table = $('table[aria-label="Itens do pack: Desempenho"]');
    await table.waitForDisplayed();
    await expect(table).toHaveElementProperty('textContent', expect.stringContaining('Sodium'));
    await expect($('button=Grupos do pack…')).toBeDisplayed();
    await screenshot('83-por-grupo');
    expect(await seriousViolationSummaries()).toEqual([]);
    await $('select[aria-label="Agrupar por"]').selectByAttribute('value', 'kind');
    expect(read('index.toml')).not.toContain('.warden');
  });

  it('CA-T31-04: com a caixa marcada, o resumo e o CHANGELOG.md trazem a nota', async () => {
    await dismissToasts();
    await $('header.packhead').$('button*=Salvar versão').click();
    const dialog = $('[role="dialog"]');
    await $('[role="dialog"]*=Número da versão').waitForDisplayed({ timeout: 60_000 });
    await expect(dialog).not.toHaveText(expect.stringContaining(NOTE));
    await dialog.$('label*=Incluir as notas dos mods no resumo').click();
    await expect(dialog).toHaveText(expect.stringContaining(NOTE));
    await screenshot('84-salvar-com-notas');
    const save = dialog.$('button*=Salvar versão 1.0.0');
    await save.waitForEnabled({ timeout: 15_000 });
    await save.click();
    await $('[role="dialog"]*=Versão 1.0.0 salva').waitForDisplayed({ timeout: 45_000 });
    await $('[role="dialog"]').$('button=Fechar').click();
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(read('CHANGELOG.md')).toContain(NOTE);
    expect(git('status', '--porcelain')).toBe('');
    notesAt100 = notesFile();
  });

  it('CA-T31-05: a nota mudada aparece em Notas e grupos e volta com a versão', async () => {
    await openDetails('Sodium');
    const field = $('[role="dialog"] textarea');
    await replaceValue(field, 'Outra nota');
    // Enter grava e sai do campo. Com Tab, o foco iria para o X do grupo, e o primeiro Esc só
    // fecharia a dica dele.
    await browser.keys(['Enter']);
    await waitNotes('Outra nota');
    await closeDrawer();

    await openSection('Histórico', 'Histórico');
    await expect($('main')).toHaveText(expect.stringContaining('1 nota'), { wait: 15_000 });
    await screenshot('85-notas-nao-salvas');

    await dismissToasts();
    await $('#versao-1-0-0').$('button=Voltar para esta versão').click();
    const confirm = $('[role="alertdialog"]');
    await confirm.waitForDisplayed();
    await confirm.$('button=Voltar para 1.0.0').click();
    await waitNotes(NOTE);
    expect(notesFile()).toBe(notesAt100);
  });
});
