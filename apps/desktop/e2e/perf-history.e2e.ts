/**
 * Desempenho entre versões no app real (W-10; SPEC T33; CA-T33-02 e 04), com o jogo simulado da
 * `warden-launcher` e o git de verdade.
 *
 * O pack é salvo em duas versões e testado uma vez em cada. As linhas que o próprio app gravou
 * dão o computador, o perfil e a árvore de cada versão; sobre elas são escritas sessões
 * sintéticas com tempos conhecidos (1.0.0: 100, 104 e 98 s; 1.1.0: 125 e 127 s). Assim o E2E
 * confere que a árvore testada é reconhecida como a da versão salva, o bloco do Histórico, a
 * página e o resultado do teste com o aviso de versão mais pesada e que nada disso é escrito na
 * pasta do pack.
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as capturas das telas.
 */
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { $, browser, expect } from '@wdio/globals';

import { seriousViolations } from './axe';
import { replaceValue } from './fields';
import { openOrImport } from './open-or-import';
import { dismissToasts } from './toasts';

const SCREENSHOTS = process.env.WARDEN_E2E_SCREENSHOTS;
const HAS_JAVA = process.env.WARDEN_E2E_HAS_JAVA === '1';

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} ausente: rode pelo wdio.conf.ts`);
  return value;
}

const DATA_ROOT = env('WARDEN_E2E_DATA_ROOT');
const PICK_FILE = env('WARDEN_E2E_PICK_FOLDER');
const PACK = join(DATA_ROOT, 'fora', 'pack-entre-versoes');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');
const REGISTRY_FILE = join(DATA_ROOT, 'config', 'packs.json');

/** Uma linha de `perf/<pack-id>.jsonl`, com o que este teste troca. */
interface PerfLine {
  sessao: string;
  arvore: string;
  carregou_ms?: number;
  primeira_abertura: boolean;
}

function sha256(data: string): string {
  return createHash('sha256').update(data).digest('hex');
}

/** Um pack vanilla 1.20.1 com o jogo simulado, que "carrega" logo depois de abrir. */
function writePack(): void {
  mkdirSync(join(PACK, 'config'), { recursive: true });
  const index = 'hash-format = "sha256"\n';
  writeFileSync(join(PACK, 'index.toml'), index);
  writeFileSync(
    join(PACK, 'pack.toml'),
    [
      'name = "Vale Entre Versões"',
      'author = "Warden"',
      'version = "1.0.0"',
      'pack-format = "packwiz:1.1.0"',
      '',
      '[index]',
      'file = "index.toml"',
      'hash-format = "sha256"',
      `hash = "${sha256(index)}"`,
      '',
      '[versions]',
      'minecraft = "1.20.1"',
      '',
    ].join('\n'),
  );
  writeFileSync(join(PACK, '.warden-fake-game'), 'marcadores 300');
}

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await browser.pause(400);
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

function packId(): string {
  const registry = JSON.parse(readFileSync(REGISTRY_FILE, 'utf8')) as { packs: { id: string }[] };
  const id = registry.packs[0]?.id;
  if (!id) throw new Error('o pack não está em packs.json');
  return id;
}

function perfFile(): string {
  return join(DATA_ROOT, 'data', 'perf', `${packId()}.jsonl`);
}

function perfLines(): PerfLine[] {
  return readFileSync(perfFile(), 'utf8')
    .split('\n')
    .filter((line) => line.startsWith('{'))
    .map((line) => JSON.parse(line) as PerfLine);
}

async function openSection(name: string): Promise<void> {
  await dismissToasts();
  await $('nav[aria-label="Seções do pack"]').$(`a*=${name}`).click();
  await $(`h1*=${name}`).waitForDisplayed({ timeout: 30_000 });
}

async function saveVersion(version: string): Promise<void> {
  await dismissToasts();
  await $('header.packhead').$('button*=Salvar versão').click();
  await $('[role="dialog"]*=Número da versão').waitForDisplayed({ timeout: 60_000 });
  const dialog = $('[role="dialog"]');
  const number = dialog.$('input.input');
  if ((await number.getValue()) !== version) await replaceValue(number, version);
  const save = dialog.$(`button*=Salvar versão ${version}`);
  await save.waitForEnabled({ timeout: 15_000 });
  await save.click();
  await $(`[role="dialog"]*=Versão ${version} salva`).waitForDisplayed({ timeout: 45_000 });
  await $('[role="dialog"]').$('button=Fechar').click();
  await $('[role="dialog"]').waitForExist({ reverse: true });
}

/** Testa até o jogo carregar, para pelo botão e devolve a linha gravada. */
async function testOnce(): Promise<PerfLine> {
  await dismissToasts();
  await $('header.packhead .testbtn__main').click();
  await $('h1*=Jogo aberto').waitForDisplayed({ timeout: 60_000 });
  await browser.waitUntil(
    async () =>
      /Abriu em\n(menos de 1 s|\d+ s)/.test(
        await browser.execute(
          () =>
            document.querySelector<HTMLElement>('section[aria-label="Desempenho do jogo"]')
              ?.innerText ?? '',
        ),
      ),
    { timeout: 30_000, timeoutMsg: 'o jogo simulado não carregou' },
  );
  await $('main').$('button=Parar jogo').click();
  const dialog = $('[role="alertdialog"]');
  await dialog.waitForDisplayed();
  await dialog.$('button=Parar jogo').click();
  await $('h1*=Encerrado por você').waitForDisplayed({ timeout: 15_000 });
  const line = perfLines().at(-1);
  if (!line) throw new Error('o teste não gravou a linha de desempenho');
  return line;
}

/** Todos os arquivos do pack, fora o `.git`. */
function packFiles(dir: string = PACK): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    if (entry.name === '.git') return [];
    const path = join(dir, entry.name);
    return entry.isDirectory() ? packFiles(path) : [path];
  });
}

describe('Desempenho entre versões (W-10; SPEC T33)', function () {
  let older: PerfLine;
  let newer: PerfLine;

  before(async function () {
    if (!HAS_JAVA) {
      // eslint-disable-next-line no-console -- aviso de teste pulado
      console.warn('sem Java (WARDEN_TEST_JAVA ou JAVA_HOME): E2E entre versões pulado');
      this.skip();
    }
    rmSync(PACK, { recursive: true, force: true });
    writePack();
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    // A instância de teste deste pack sai junto: os outros E2E contam as instâncias.
    try {
      rmSync(join(DATA_ROOT, 'data', 'instances', packId()), { recursive: true, force: true });
      rmSync(perfFile(), { force: true });
    } catch {
      // Sem registro: nada foi aberto.
    }
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(REGISTRY_FILE, { force: true });
    rmSync(PACK, { recursive: true, force: true });
  });

  it('salva duas versões e testa cada uma: cada teste grava a árvore da versão', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    writeFileSync(PICK_FILE, PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    const open = $('button=Abrir pack');
    const notNow = $('button=Agora não');
    await browser.waitUntil(async () => (await open.isExisting()) || (await notNow.isExisting()), {
      timeout: 60_000,
      timeoutMsg: 'Abrir pack não ficou pronto',
    });
    if (await notNow.isExisting()) await notNow.click();
    else await open.click();
    await $('h1*=Mods').waitForDisplayed({ timeout: 60_000 });

    await saveVersion('1.0.0');
    older = await testOnce();
    writeFileSync(join(PACK, 'config', 'extra.toml'), 'extra = true\n');
    await openSection('Mods');
    // Como a pessoa voltando para a janela depois de mexer no arquivo por fora.
    await browser.execute(() => {
      document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
    });
    await expect($('header.packhead')).toHaveText(expect.stringMatching(/alteraç/), {
      wait: 15_000,
    });
    await saveVersion('1.1.0');
    newer = await testOnce();
    expect(newer.arvore).not.toBe(older.arvore);
  });

  it('CA-T33-02: o bloco do Histórico e a página mostram a versão mais pesada; axe', async () => {
    const session = (line: PerfLine, seconds: number): string =>
      JSON.stringify({
        ...line,
        sessao: `sintetica-${String(seconds)}`,
        carregou_ms: seconds * 1000,
        primeira_abertura: false,
      });
    const firstLaunch = perfLines()[0];
    if (!firstLaunch) throw new Error('sem a linha da primeira abertura');
    writeFileSync(
      perfFile(),
      [
        JSON.stringify(firstLaunch),
        'linha estragada',
        ...[100, 104, 98].map((seconds) => session(older, seconds)),
        ...[125, 127].map((seconds) => session(newer, seconds)),
        '',
      ].join('\n'),
    );

    await openSection('Histórico');
    const block = $('section[aria-labelledby]*=Ver desempenho entre versões');
    await block.waitForDisplayed({ timeout: 30_000 });
    await expect(block).toHaveText(
      expect.stringContaining('1.1.0 abre em 2 min 6 s, 26% mais lenta que a 1.0.0'),
    );
    await screenshot('53-historico-desempenho');

    await block.$('a*=Ver desempenho entre versões').click();
    await $('h1*=Desempenho entre versões').waitForDisplayed({ timeout: 30_000 });
    const main = $('main');
    await expect(main).toHaveText(expect.stringContaining('A versão 1.1.0 está mais pesada'));
    await expect(main).toHaveText(expect.stringContaining('+26 s (+26%) · mais pesada'));
    await expect(main).toHaveText(expect.stringContaining('1 teste ficou de fora · Ver por quê'));
    expect(await seriousViolations()).toEqual([]);
    await screenshot('54-desempenho-entre-versoes');
  });

  it('o resultado de um teste da versão mais pesada leva o aviso; axe', async () => {
    // Este teste abre em segundos e a mediana da 1.1.0 continua sendo a das sessões sintéticas.
    await testOnce();
    const notice = $('.alert*=Esta versão está mais pesada');
    await notice.waitForDisplayed({ timeout: 30_000 });
    await expect(notice).toHaveText(expect.stringContaining('25% mais lenta que a 1.0.0'));
    await notice.scrollIntoView({ block: 'center' });
    expect(await seriousViolations()).toEqual([]);
    await screenshot('55-teste-mais-pesada');
  });

  it('CA-T33-04: nenhuma métrica vai para a pasta do pack', () => {
    const metrics = packFiles().filter((path) => /\.jsonl$|[\\/]perf[\\/]/.test(path));
    expect(metrics).toEqual([]);
  });
});
