/**
 * CurseForge em Adicionar no app real (P1-10; SPEC T08 e T09), com o packwiz de verdade e a
 * CurseForge e o Modrinth simulados (servidor de fixtures; nada vai à internet).
 *
 * O pack é o que o packwiz real gerou para o Fabric 1.21.1
 * (`crates/warden-packwiz/tests/fixtures/packwiz-output/fabric-1.21.1`), sem o Sodium.
 *
 * - Sem chave: só o Modrinth, com o aviso, e nenhuma requisição à CurseForge (CA-T08-06).
 * - Com chave: o Sodium nas duas fontes aparece uma vez ("Modrinth e CurseForge"), o mod só da
 *   CurseForge vem marcado "CurseForge" e o bloqueado "Download manual necessário" (CA-T08-08).
 * - A pré-visualização confere o SHA-1; escolher a CurseForge grava `mode = "metadata:curseforge"`.
 * - Um mod da CurseForge entra com a dependência obrigatória dele, numa gravação só.
 * - Link do projeto colado no campo: a pré-visualização abre, e a versão escolhida é lida pelo
 *   packwiz (`--addon-id`/`--file-id`) numa cópia do pack antes de entrar (CA-T08-03).
 * - Chave recusada: aviso certo e a CurseForge não é mais consultada; fonte com erro: aviso com
 *   "Tentar de novo" e os resultados do Modrinth (CA-T08-09).
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as capturas das telas.
 */
import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { $, $$, browser, expect } from '@wdio/globals';
import { Key } from 'webdriverio';

import { seriousViolationSummaries } from './axe';
import { CF_LINK, CHAVE_BOA, CHAVE_COM_ERRO, CHAVE_RECUSADA } from './mock-server/curseforge';
import { dismissToasts } from './toasts';
import { openOrImport } from './open-or-import';
import { openAddPage } from './steps';

const SCREENSHOTS = process.env.WARDEN_E2E_SCREENSHOTS;

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} ausente: rode pelo wdio.conf.ts`);
  return value;
}

const DATA_ROOT = env('WARDEN_E2E_DATA_ROOT');
const PICK_FILE = env('WARDEN_E2E_PICK_FOLDER');
const MOCK_URL = env('WARDEN_E2E_MOCK_URL');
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
const PACK = join(DATA_ROOT, 'fora', 'pack-curseforge');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');
const REGISTRY_FILE = join(DATA_ROOT, 'config', 'packs.json');
/** Onde o cofre de teste (arquivo) guarda a chave da CurseForge (`WARDEN_SECRET_BACKEND`). */
const KEY_FILE = join(DATA_ROOT, 'cofre-de-teste', 'curseforge-api-key');

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await browser.pause(400);
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

function pickNext(folder: string): void {
  writeFileSync(PICK_FILE, folder);
}

function read(path: string): string {
  return readFileSync(join(PACK, path), 'utf8').replace(/\r\n/g, '\n');
}

function setKey(key: string | null): void {
  if (key === null) {
    rmSync(KEY_FILE, { force: true });
    return;
  }
  mkdirSync(join(DATA_ROOT, 'cofre-de-teste'), { recursive: true });
  writeFileSync(KEY_FILE, key);
}

/** Tira o Sodium do pack copiado, como se ele nunca tivesse entrado (índice e hash dele). */
function removeSodium(): void {
  rmSync(join(PACK, 'mods', 'sodium.pw.toml'));
  const index = read('index.toml').replace(
    /\[\[files\]\]\nfile = "mods\/sodium\.pw\.toml"\nhash = "[0-9a-f]+"\nmetafile = true\n\n/,
    '',
  );
  expect(index).not.toContain('sodium');
  writeFileSync(join(PACK, 'index.toml'), index);
  const hash = createHash('sha256').update(index).digest('hex');
  writeFileSync(
    join(PACK, 'pack.toml'),
    read('pack.toml').replace(/^hash = "[0-9a-f]+"$/m, `hash = "${hash}"`),
  );
}

/** Espera um aviso (toast) com o texto; um aviso de erro falha na hora, com a frase. */
async function waitToast(text: string): Promise<void> {
  let seen = '';
  await browser.waitUntil(
    async () => {
      seen = await browser.execute(() =>
        Array.from(document.querySelectorAll('.toast'))
          .map((toast) => toast.textContent)
          .join(' | '),
      );
      return seen.includes(text) || seen.includes('Não foi possível') || /erro/i.test(seen);
    },
    { timeout: 45_000, timeoutMsg: `aviso "${text}" não apareceu (avisos: ${seen})` },
  );
  expect(seen).toContain(text);
}

/** Texto completo de um elemento (inclusive opções de seletores e o que está fora da tela). */
async function fullText(selector: string): Promise<string> {
  return browser.execute((sel) => document.querySelector(sel)?.textContent ?? '', selector);
}

/** As requisições que o servidor de fixtures recebeu até agora. */
async function mockRequests(): Promise<string[]> {
  const response = await fetch(`${MOCK_URL}/__requests`);
  return (await response.json()) as string[];
}

async function curseforgeRequests(): Promise<string[]> {
  return (await mockRequests()).filter((request) => request.includes(' /curseforge/'));
}

async function resetRequests(): Promise<void> {
  await fetch(`${MOCK_URL}/__reset`, { method: 'POST' });
}

/**
 * Busca um texto novo (outra consulta, para não vir do cache de 5 minutos da tela).
 *
 * Não usa o `setValue`: ele limpa o campo pelo WebDriver (sem evento `input`, que o React não
 * vê) e só depois digita. Se a tela renderizar nesse intervalo (os resultados da busca anterior
 * chegando), o React devolve ao campo o texto antigo e o novo é digitado depois dele
 * ("sodiumsodium recusada"). Aqui o texto sai como o usuário o apaga, e a digitação só começa
 * com o campo vazio também para o React.
 */
async function searchFor(text: string): Promise<void> {
  const field = $('input[type="search"]');
  await field.click();
  await browser.keys([Key.Ctrl, 'a']);
  await browser.keys(Key.Backspace);
  await browser.waitUntil(async () => (await field.getValue()) === '', {
    timeoutMsg: 'o campo de busca não ficou vazio',
  });
  await field.addValue(text);
  let seen = '';
  await browser
    .waitUntil(async () => (seen = await field.getValue()) === text)
    .catch(() => {
      throw new Error(`o campo de busca ficou com "${seen}" em vez de "${text}"`);
    });
}

/** A linha de resultado com este nome. */
function row(name: string) {
  return $(
    `.//div[@role="row"][.//button[contains(@class,"tname__n")][normalize-space()="${name}"]]`,
  );
}

/** Quantas vezes o nome aparece na lista. */
async function countResults(name: string): Promise<number> {
  return browser.execute(
    (wanted) =>
      Array.from(document.querySelectorAll('.tname__n')).filter((b) => b.textContent === wanted)
        .length,
    name,
  );
}

describe('Adicionar pela CurseForge (P1-10)', () => {
  before(async () => {
    rmSync(PACK, { recursive: true, force: true });
    mkdirSync(join(DATA_ROOT, 'fora'), { recursive: true });
    cpSync(FIXTURE, PACK, { recursive: true });
    removeSodium();
    pickNext('');
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    setKey(null);
    await resetRequests();
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    // Devolve a pasta de dados como estava para os testes que rodam depois.
    setKey(null);
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(REGISTRY_FILE, { force: true });
    rmSync(join(DATA_ROOT, 'cache'), { recursive: true, force: true });
  });

  it('abre o pack e a página Adicionar', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    pickNext(PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    await $('button=Abrir pack').click();
    await $('h1=Fixture Fabric').waitForDisplayed({ timeout: 60_000 });
    await $('tr.modrow*=Lithium').waitForDisplayed({ timeout: 30_000 });
    await openAddPage(PACK);
  });

  it('CA-T08-06: sem chave, só o Modrinth, com o aviso e nenhuma requisição à CurseForge', async () => {
    await resetRequests();
    await searchFor('sodium');
    await $('button.tname__n=Sodium').waitForDisplayed({ timeout: 30_000 });
    await $('div.alert*=Mostrando só o Modrinth.').waitForDisplayed();
    const body = await $('body').getText();
    expect(body).toContain('Para buscar também na CurseForge, informe sua chave em Configurações.');
    await expect($('a=Abrir Configurações')).toBeDisplayed();
    expect(await row('Sodium').getText()).not.toContain('CurseForge');
    expect(await curseforgeRequests()).toEqual([]);
    expect(await seriousViolationSummaries()).toEqual([]);
    await screenshot('01-sem-chave');
  });

  it('CA-T08-08: com chave, o Sodium das duas fontes aparece uma vez; o resto vem marcado', async () => {
    setKey(CHAVE_BOA);
    await searchFor('sodium mod');
    await $('.trow*=Mod Só da CurseForge').waitForDisplayed({ timeout: 30_000 });
    expect(await $('body').getText()).not.toContain('Mostrando só o Modrinth.');
    expect(await countResults('Sodium')).toBe(1);
    // A fonte é a marca (quadrado e losango), com o nome para o leitor de tela.
    const text = async (name: string) => String(await row(name).getProperty('textContent'));
    expect(await text('Sodium')).toContain('Modrinth e CurseForge');
    const only = await text('Mod Só da CurseForge');
    expect(only).toContain('CurseForge');
    expect(only).not.toContain('Modrinth');
    expect(await text('Mod Bloqueado')).toContain('Download manual');
    // A chave do usuário foi a que a CurseForge recebeu.
    expect((await curseforgeRequests()).length).toBeGreaterThan(0);
    expect(await seriousViolationSummaries()).toEqual([]);
    await screenshot('02-com-chave');
  });

  it('a pré-visualização confere o SHA-1; escolher a CurseForge grava mode = "metadata:curseforge"', async () => {
    await $('button.tname__n=Sodium').click();
    const preview = $('aside.disc__preview');
    await preview.waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(
      async () => (await fullText('aside.disc__preview')).includes('o SHA-1 confere'),
      { timeout: 30_000, timeoutMsg: 'a conferência do SHA-1 não apareceu' },
    );
    expect(await fullText('aside.disc__preview')).toContain('Modrinth (recomendada)');
    await screenshot('03-previa-duas-fontes');

    await $$('aside.disc__preview select')[0]?.selectByVisibleText('CurseForge');
    await browser.waitUntil(
      async () =>
        (await fullText('aside.disc__preview')).includes('sodium-fabric-0.6.0+mc1.21.1.jar') ||
        (await fullText('aside.disc__preview')).includes('(mais nova compatível)'),
      { timeout: 30_000 },
    );
    await dismissToasts();
    await preview.$('button=Adicionar ao pack').click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed();
    await browser.waitUntil(
      async () => (await fullText('[role="dialog"]')).includes('entrar no pack'),
      { timeout: 30_000, timeoutMsg: 'o plano não apareceu no diálogo' },
    );
    expect(await fullText('[role="dialog"]')).toContain('Lado não informado em 1 item: Sodium.');
    await screenshot('04-dependencias-curseforge');
    await dialog.$('button=Adicionar 1 item').click();
    await waitToast('1 item adicionado ao pack');
    await dialog.waitForExist({ reverse: true });

    const sodium = read('mods/sodium.pw.toml');
    expect(sodium).toContain('mode = "metadata:curseforge"');
    expect(sodium).toContain('hash-format = "sha1"');
    expect(sodium).toContain('hash = "003c114c85ca88ef3362e018deb6aca0c682d6a1"');
    expect(sodium).toContain('project-id = 394468');
    expect(sodium).toContain('side = "both"');
    expect(sodium).not.toContain('[update.modrinth]');
    expect(read('index.toml')).toContain('mods/sodium.pw.toml');
    await row('Sodium').$('.tag*=No pack').waitForDisplayed({ timeout: 30_000 });
  });

  it('um mod só da CurseForge entra com a dependência obrigatória, numa gravação só', async () => {
    await dismissToasts();
    await $('input[aria-label="Marcar Mod Só da CurseForge para adicionar"]').click();
    await $('button=Adicionar 1 ao pack').click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed();
    await browser.waitUntil(
      async () => (await fullText('[role="dialog"]')).includes('Biblioteca da CurseForge'),
      { timeout: 30_000, timeoutMsg: 'a dependência não apareceu no plano' },
    );
    expect(await fullText('[role="dialog"]')).toContain('obrigatória');
    await screenshot('05-dependencia-curseforge');
    await dialog.$('button=Adicionar 2 itens').click();
    await waitToast('2 itens adicionados ao pack');
    await dialog.waitForExist({ reverse: true });
    expect(read('mods/mod-so-da-curseforge.pw.toml')).toContain('mode = "metadata:curseforge"');
    expect(read('mods/biblioteca-curseforge.pw.toml')).toContain('metadata:curseforge');
    const index = read('index.toml');
    expect(index).toContain('mods/mod-so-da-curseforge.pw.toml');
    expect(index).toContain('mods/biblioteca-curseforge.pw.toml');
    expect(await $('a[aria-label="Voltar para Mods · 3 adicionados"]').isExisting()).toBe(true);
  });

  it('CA-T08-03: link de projeto da CurseForge: a versão escolhida passa pelo packwiz', async () => {
    await dismissToasts();
    await resetRequests();
    const before = read('index.toml');
    await searchFor('https://www.curseforge.com/minecraft/mc-mods/mod-do-link');
    const preview = $('aside.disc__preview');
    await preview.waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(
      async () => (await fullText('aside.disc__preview')).includes('Mod do Link'),
      { timeout: 30_000, timeoutMsg: 'a pré-visualização do link não abriu' },
    );
    await browser.waitUntil(async () => (await preview.$$('select').length) > 0, {
      timeout: 30_000,
      timeoutMsg: 'o seletor de versão não apareceu',
    });
    // Um link lido por vez: digitar o link não lê cada pedaço dele.
    expect(
      (await curseforgeRequests()).filter((request) => request.includes('slug=')),
    ).toHaveLength(1);
    await screenshot('06-link-de-projeto');
    await dismissToasts();
    await preview.$('button=Adicionar ao pack').click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 60_000 });
    await browser.waitUntil(
      async () => (await fullText('[role="dialog"]')).includes('entrar no pack'),
      { timeout: 30_000, timeoutMsg: 'o plano não apareceu no diálogo' },
    );
    // Quem leu a versão foi o packwiz, numa cópia: ele pede o arquivo um a um.
    const requests = await curseforgeRequests();
    expect(requests).toContain(
      `GET /curseforge/mods/${String(CF_LINK)}/files/${String(CF_LINK * 10)}`,
    );
    expect(read('index.toml')).toBe(before);
    await dialog.$('button=Adicionar 1 item').click();
    await waitToast('1 item adicionado ao pack');
    await dialog.waitForExist({ reverse: true });
    const text = read('mods/mod-do-link.pw.toml');
    expect(text).toContain('mode = "metadata:curseforge"');
    expect(text).toContain(`project-id = ${String(CF_LINK)}`);
    expect(text).toContain(`file-id = ${String(CF_LINK * 10)}`);
    expect(read('index.toml')).toContain('mods/mod-do-link.pw.toml');
    await searchFor('sodium');
  });

  it('chave recusada: aviso certo e a CurseForge não é mais consultada', async () => {
    await dismissToasts();
    setKey(CHAVE_RECUSADA);
    await searchFor('sodium recusada');
    await $('div.alert*=A CurseForge recusou a chave.').waitForDisplayed({ timeout: 30_000 });
    expect(await $('body').getText()).toContain(
      'Confira em Configurações. Mostrando só o Modrinth.',
    );
    await $('button.tname__n=Sodium Extra').waitForDisplayed({ timeout: 30_000 });
    await screenshot('07-chave-recusada');
    // A segunda busca com a mesma chave nem pergunta à CurseForge.
    await resetRequests();
    await searchFor('sodium de novo');
    await $('div.alert*=A CurseForge recusou a chave.').waitForDisplayed({ timeout: 30_000 });
    await $('button.tname__n=Sodium Extra').waitForDisplayed({ timeout: 30_000 });
    expect(await curseforgeRequests()).toEqual([]);
  });

  it('CA-T08-09: CurseForge com erro 500 mostra o Modrinth e o aviso com "Tentar de novo"', async () => {
    setKey(CHAVE_COM_ERRO);
    await searchFor('sodium com erro');
    await $('div.alert*=Não foi possível buscar no CurseForge agora.').waitForDisplayed({
      timeout: 60_000,
    });
    await $('button.tname__n=Sodium Extra').waitForDisplayed({ timeout: 30_000 });
    await expect($('button=Tentar de novo')).toBeDisplayed();
    await screenshot('08-fonte-com-erro');
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('voltar para Mods mostra os itens da CurseForge na lista', async () => {
    setKey(CHAVE_BOA);
    await $('a[aria-label^="Voltar para Mods"]').click();
    await $('h1=Mods').waitForDisplayed();
    await $('tr.modrow*=Sodium').waitForDisplayed({ timeout: 30_000 });
    await $('tr.modrow*=Biblioteca da CurseForge').waitForDisplayed({ timeout: 30_000 });
    // A imagem do mod chega depois da lista, pelo warden-img://, e carrega de verdade (T06).
    const image = () => $('tr.modrow*=Mod Só da CurseForge').$('img.tile__image');
    await image().waitForExist({ timeout: 30_000 });
    expect(await image().getAttribute('src')).toContain('warden-img');
    // A imagem só é pedida com a linha à vista (`loading="lazy"`), e ela pode nascer abaixo da dobra.
    await image().scrollIntoView({ block: 'center' });
    await browser.waitUntil(async () => Number(await image().getProperty('naturalWidth')) > 0, {
      timeout: 15_000,
      timeoutMsg: 'a imagem do mod da CurseForge não carregou na lista',
    });
  });
});
