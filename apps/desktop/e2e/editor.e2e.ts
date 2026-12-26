/**
 * Pack aberto no app real (P1-08; SPEC T05, T06, T07 e T11), com o packwiz de verdade e as
 * respostas gravadas do Modrinth (servidor de fixtures; nada vai à internet).
 *
 * O pack é o que o packwiz real gerou para o Fabric 1.21.1
 * (`crates/warden-packwiz/tests/fixtures/packwiz-output/fabric-1.21.1`): mods do Modrinth, da
 * CurseForge e de link direto, um resource pack e um shader.
 *
 * - Abre em Mods com o cabeçalho e as 6 seções (CA-T05-03); versão legível, nunca um ID.
 * - Lado na linha grava só a linha `side` do `.pw.toml` (CA-T06-03, um item).
 * - Detalhes do Modrinth (respostas gravadas) e da CurseForge sem chave (CA-T07-02).
 * - Informações do pack: mudar o nome muda só a linha `name` do `pack.toml` (CA-T11-01).
 * - Ajustes do teste: Java automático com o motivo; nada no pack muda.
 * - Remover apaga o `.pw.toml` e a entrada do índice (CA-T06-04).
 * - Um `.pw.toml` quebrado e um jar fora do índice aparecem como linhas com problema.
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as capturas das telas.
 */
import { createHash } from 'node:crypto';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { join, relative } from 'node:path';

import { $, $$, browser, expect } from '@wdio/globals';

import { seriousViolationSummaries } from './axe';
import { dismissToasts } from './toasts';
import { openOrImport } from './open-or-import';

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
const PACK = join(DATA_ROOT, 'fora', 'pack-fabric');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');
const REGISTRY_FILE = join(DATA_ROOT, 'config', 'packs.json');

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  // Os avisos (toasts) das etapas anteriores cobririam a tela: saem antes da captura.
  await dismissToasts();
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

function pickNext(folder: string): void {
  writeFileSync(PICK_FILE, folder);
}

function read(path: string): string {
  return readFileSync(join(PACK, path), 'utf8').replace(/\r\n/g, '\n');
}

/** As linhas que mudaram entre dois textos com o mesmo número de linhas. */
function changedLines(before: string, after: string): string[] {
  const a = before.split('\n');
  const b = after.split('\n');
  expect(b.length).toBe(a.length);
  return b.filter((line, index) => line !== a[index]);
}

/** Hash de todos os arquivos do pack (caminho + conteúdo), sem a pasta do git. */
function folderHash(dir: string): string {
  const hash = createHash('sha256');
  const walk = (current: string) => {
    for (const entry of readdirSync(current).sort()) {
      if (entry === '.git') continue;
      const path = join(current, entry);
      if (statSync(path).isDirectory()) {
        walk(path);
      } else {
        hash.update(relative(dir, path));
        hash.update(readFileSync(path));
      }
    }
  };
  walk(dir);
  return hash.digest('hex');
}

/** A linha da lista de Mods de um item, pelo nome. */
function modRow(name: string) {
  return $(`tr.modrow*=${name}`);
}

/** Espera um aviso (toast) e confere o texto; um aviso de erro falha na hora, com a frase. */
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

/** Texto completo de um elemento (inclusive o que está fora da área visível do painel). */
async function fullText(selector: string): Promise<string> {
  return browser.execute((sel) => document.querySelector(sel)?.textContent ?? '', selector);
}

/** Fecha o painel ou diálogo aberto, se houver. */
async function closeOverlay(): Promise<void> {
  if (await $('[role="dialog"]').isExisting()) {
    await browser.keys('Escape');
    await $('[role="dialog"]').waitForExist({ reverse: true });
  }
}

interface DrawerMetrics {
  windowHeight: number;
  drawerBottom: number;
  footerBottom: number;
  /** Altura do conteúdo e da área visível do corpo do painel. */
  content: number;
  visible: number;
  scrollTop: number;
  /** O fim de "Mais opções" (o último bloco) está dentro da área visível do corpo. */
  lastBlockVisible: boolean;
  /** Janela e blocos em volta do corpo que saíram do lugar. */
  moved: string[];
}

/** Medidas do painel lateral aberto. */
async function drawerMetrics(): Promise<DrawerMetrics> {
  return browser.execute(() => {
    const bottom = (selector: string) =>
      document.querySelector(selector)?.getBoundingClientRect().bottom ?? Number.NaN;
    const body = document.querySelector('.drawer__body');
    const moved = window.scrollY === 0 ? [] : [`janela: ${String(window.scrollY)}`];
    for (let block = body?.parentElement ?? null; block; block = block.parentElement) {
      if (block.scrollTop !== 0) moved.push(`${block.className}: ${String(block.scrollTop)}`);
    }
    return {
      windowHeight: window.innerHeight,
      drawerBottom: bottom('.drawer'),
      footerBottom: bottom('.drawer__foot'),
      content: body?.scrollHeight ?? 0,
      visible: body?.clientHeight ?? 0,
      scrollTop: body?.scrollTop ?? 0,
      lastBlockVisible: bottom('[data-testid="mais-opcoes"]') <= bottom('.drawer__body') + 1,
      moved,
    };
  });
}

/**
 * Espera o painel aparecer desenhado, com a animação de entrada no fim. No WebKitGTK, a roda que
 * chega antes do primeiro quadro com o painel se perde, com o alvo certo e sem ninguém cancelar
 * (medido: antes do quadro, sempre; depois dele, nunca). A pessoa ainda nem vê o painel nessa
 * hora; o driver é rápido o bastante para chegar antes. São dois quadros porque o aviso do
 * primeiro vem antes de ele ser desenhado.
 */
async function drawerPainted(): Promise<void> {
  await browser.execute(async () => {
    const entering = document.querySelector('.drawer')?.getAnimations() ?? [];
    await Promise.allSettled(entering.map((animation) => animation.finished));
    for (let frame = 0; frame < 2; frame += 1) {
      await new Promise((done) => requestAnimationFrame(done));
    }
  });
}

/**
 * O painel inteiro cabe na janela e, se o conteúdo não cabe no corpo, o corpo rola: pela roda do
 * mouse (rolar só por script não provaria que a pessoa consegue) e até o último bloco. É uma roda
 * só: painel que ignora a roda, ou que volta sozinho para o topo, reprova.
 */
async function expectDrawerScrollsInside(): Promise<void> {
  await browser.execute(() => {
    document.querySelector('.drawer__body')?.scrollTo({ top: 0 });
  });
  await drawerPainted();
  const before = await drawerMetrics();
  expect(before.drawerBottom).toBeLessThanOrEqual(before.windowHeight + 1);
  expect(before.footerBottom).toBeLessThanOrEqual(before.windowHeight + 1);
  expect(before.moved).toEqual([]);

  if (before.content > before.visible + 1) {
    await browser
      .action('wheel')
      .scroll({ origin: await $('.drawer__body').getElement(), deltaY: 200, duration: 0 })
      .perform();
    await browser.waitUntil(async () => (await drawerMetrics()).scrollTop > 0, {
      timeout: 10_000,
      timeoutMsg: 'a roda do mouse não rolou o painel de detalhes',
    });
    await drawerPainted();
    expect((await drawerMetrics()).scrollTop).toBeGreaterThan(0);
    await browser.execute(() => {
      const body = document.querySelector('.drawer__body');
      body?.scrollTo({ top: body.scrollHeight });
    });
  }
  const after = await drawerMetrics();
  expect(after.lastBlockVisible).toBe(true);
  expect(after.footerBottom).toBeLessThanOrEqual(after.windowHeight + 1);
  expect(after.moved).toEqual([]);
}

/** Abre ou fecha um bloco recolhível do painel, sem o clique do driver (que rolaria o painel). */
async function setDisclosure(summary: string, open: boolean): Promise<void> {
  const found = await browser.execute(
    (text, value) => {
      const block = Array.from(document.querySelectorAll('.drawer__body details')).find(
        (item) => item.querySelector('summary')?.textContent === text,
      );
      if (!(block instanceof HTMLDetailsElement)) return false;
      block.open = value;
      return true;
    },
    summary,
    open,
  );
  expect(found).toBe(true);
}

describe('Pack aberto: cabeçalho, Mods, detalhes e informações (P1-08)', () => {
  before(async () => {
    rmSync(PACK, { recursive: true, force: true });
    mkdirSync(join(DATA_ROOT, 'fora'), { recursive: true });
    cpSync(FIXTURE, PACK, { recursive: true });
    pickNext('');
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    // Devolve a pasta de dados vazia para o packs.e2e.ts, que roda depois.
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(REGISTRY_FILE, { force: true });
  });

  it('abre o pack em Mods, com o cabeçalho e exatamente as 6 seções e a Loja de mods (CA-T05-03)', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    pickNext(PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    await $('button=Abrir pack').click();

    await $('h1=Fixture Fabric').waitForDisplayed({ timeout: 60_000 });
    await $('h1=Mods').waitForDisplayed();
    await modRow('Sodium').waitForDisplayed();
    const header = $('header.packhead');
    await expect(header).toHaveText(expect.stringContaining('Minecraft 1.21.1'));
    await expect(header).toHaveText(expect.stringContaining('Fabric 0.16.14'));
    await expect(header.$('a*=Meus packs')).toExist();
    const names = await $$('nav[aria-label="Seções do pack"] .secmenu__name').map((el) =>
      el.getText(),
    );
    expect(names).toEqual([
      'Mods',
      'Loja de mods',
      'Configs',
      'Problemas',
      'Sensor Sculk',
      'Histórico',
      'Exportar',
    ]);
    await expect($('h1=Mods')).toExist();
    await screenshot('20-pack-aberto-mods');
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('versão legível pelo cache do Modrinth e pelo arquivo; nunca um ID (CA-T06-02)', async () => {
    // Sodium: número da versão das respostas gravadas do Modrinth.
    // A versão corta com reticências, e o WebKitGTK não devolve esse texto no `getText()`.
    await expect(modRow('Sodium')).toHaveElementProperty(
      'textContent',
      expect.stringContaining('mc1.21.1-0.8.13-fabric'),
    );
    await expect(modRow('Jade')).toHaveText(expect.stringContaining('CurseForge'));
    await expect(modRow('Text Placeholder API')).toHaveText(expect.stringContaining('Link direto'));
    const text = await fullText('main');
    for (const id of ['SMxNOGZ6', 'AANobbMI', '8591528', '324717']) {
      expect(text).not.toContain(id);
    }
    await expect($('button*=Resource packs')).toExist();
    await expect($('button*=Shaders')).toExist();
  });

  it('lado na linha muda só a linha side do .pw.toml (CA-T06-03, um item)', async () => {
    const before = read('mods/lithium.pw.toml');
    const select = $('select[aria-label="Lado de Lithium"]');
    const current = await select.getValue();
    const next = current === 'client' ? 'server' : 'client';
    await select.selectByAttribute('value', next);
    await waitToast('Concluída: Alterar lado');
    const after = read('mods/lithium.pw.toml');
    expect(changedLines(before, after)).toEqual([`side = "${next}"`]);
  });

  it('detalhes do Modrinth num painel lateral, sem sair da lista', async () => {
    await closeOverlay();
    await modRow('Sodium').$('button=Sodium').click();
    const drawer = $('[role="dialog"]');
    await drawer.waitForDisplayed();
    await browser.waitUntil(async () =>
      (await fullText('[role="dialog"]')).includes('mc1.21.1-0.8.13-fabric'),
    );
    const text = await fullText('[role="dialog"]');
    expect(text).toContain('Detalhes do mod');
    expect(text).toContain('sodium-fabric-0.8.13+mc1.21.1.jar');
    await screenshot('21-detalhes-modrinth');
    expect(await seriousViolationSummaries()).toEqual([]);
    await closeOverlay();
  });

  it('CurseForge sem chave: avisa e ainda mostra nome, arquivo, lado e hash (CA-T07-02)', async () => {
    await modRow('Jade').$('button*=Jade').click();
    const drawer = $('[role="dialog"]');
    await drawer.waitForDisplayed();
    await browser.waitUntil(async () =>
      (await fullText('[role="dialog"]')).includes('Detalhes da CurseForge precisam da chave'),
    );
    const metafile = read('mods/jade.pw.toml');
    const filename = /filename = "(.+)"/.exec(metafile)?.[1] ?? '';
    const hash = /hash = "(.+)"/.exec(metafile)?.[1] ?? '';
    const text = await fullText('[role="dialog"]');
    expect(text).toContain(filename);
    // O hash fica numa linha, abreviado (início…fim), com o completo no `title` (P3).
    expect(hash.length).toBeGreaterThan(20);
    expect(text).toContain(`${hash.slice(0, 8)}…${hash.slice(-8)}`);
    await expect(drawer.$(`[title="${hash}"]`)).toExist();
    await screenshot('22-detalhes-curseforge-sem-chave');
    await closeOverlay();
  });

  it('Informações do pack: mudar o nome muda só a linha name do pack.toml (CA-T11-01)', async () => {
    await closeOverlay();
    const before = read('pack.toml');
    await $('header.packhead').$('button*=Editar informações').click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed();
    const nameId = await dialog.$('label=Nome').getAttribute('for');
    const name = $(`[id="${nameId ?? ''}"]`);
    await browser.waitUntil(async () => (await name.getValue()) === 'Fixture Fabric');
    await screenshot('23-informacoes-do-pack');
    expect(await seriousViolationSummaries()).toEqual([]);
    await name.setValue('Vale Fabric');
    await dialog.$('button=Salvar').click();
    await $('h1=Vale Fabric').waitForDisplayed({ timeout: 30_000 });
    await dialog.waitForExist({ reverse: true });
    expect(changedLines(before, read('pack.toml'))).toEqual(['name = "Vale Fabric"']);
  });

  it('Ajustes do teste: Java automático com o motivo; grava em packs.json e o pack não muda', async () => {
    const before = folderHash(PACK);
    await dismissToasts();
    const more = $('header.packhead').$('button*=Mais opções do teste');
    await more.waitForClickable();
    await more.click();
    await $('[role="menu"]').$('div*=Ajustes do teste neste computador').click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed();
    await dialog.$('option=Automático: Java 21').waitForExist({ timeout: 30_000 });
    await expect(dialog).toHaveText(expect.stringContaining('Por que não o Java 25?'));
    await screenshot('24-ajustes-do-teste');
    expect(await seriousViolationSummaries()).toEqual([]);
    const memoryId = await dialog.$('label=Memória do teste').getAttribute('for');
    await $(`[id="${memoryId ?? ''}"]`).selectByAttribute('value', '6144');
    await dialog.$('button=Salvar ajustes').click();
    await waitToast('Ajustes do teste salvos.');
    await dialog.waitForExist({ reverse: true });
    expect(readFileSync(REGISTRY_FILE, 'utf8')).toContain('"testSettings"');
    expect(folderHash(PACK)).toBe(before);
  });

  it('Remover apaga o .pw.toml e a entrada do índice (CA-T06-04)', async () => {
    // O aviso de "Ajustes salvos" da etapa anterior pode cobrir as ações dos selecionados.
    await dismissToasts();
    const select = $('input[aria-label="Selecionar Mod Menu"]');
    await select.waitForClickable();
    await select.click();
    await expect(select).toBeSelected();
    await $('[aria-label="Ações para os selecionados"]').$('button*=Remover').click();
    const dialog = $('[role="alertdialog"]');
    await dialog.waitForDisplayed();
    await expect(dialog).toHaveText(expect.stringContaining('Remover Mod Menu?'));
    await browser.waitUntil(async () =>
      (await fullText('[role="alertdialog"]')).includes('depende disso'),
    );
    await screenshot('25-remover');
    await dialog.$('button=Remover Mod Menu').click();
    await waitToast('Concluída: Remover do pack');
    expect(existsSync(join(PACK, 'mods', 'modmenu.pw.toml'))).toBe(false);
    expect(read('index.toml')).not.toContain('modmenu');
    await expect(modRow('Mod Menu')).not.toExist();
  });

  it('arquivo quebrado e jar fora do índice viram linhas com problema; o resto segue (CA-T06-01)', async () => {
    writeFileSync(join(PACK, 'mods', 'quebrado.pw.toml'), 'name = "Quebrado\nfilename = ');
    const index = read('index.toml');
    writeFileSync(
      join(PACK, 'index.toml'),
      `${index}\n[[files]]\nfile = "mods/quebrado.pw.toml"\nhash = "${'0'.repeat(64)}"\nmetafile = true\n`,
    );
    writeFileSync(join(PACK, 'mods', 'solto-1.0.jar'), 'não é um jar de verdade');
    await browser.refresh();
    await $('h1=Mods').waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(
      async () => (await fullText('main')).includes('1 arquivo do pack não pôde ser lido.'),
      { timeout: 30_000 },
    );
    await expect(modRow('quebrado.pw.toml')).toHaveText(expect.stringMatching(/arquivo inválido/i));
    await expect(modRow('solto-1.0.jar')).toHaveText(expect.stringMatching(/fora do índice/i));
    await expect(modRow('Sodium')).toExist();
    await screenshot('26-mods-com-problemas');
    expect(await seriousViolationSummaries()).toEqual([]);
  });

  it('em 1024 px (largura mínima) o pack aberto não estoura na horizontal', async () => {
    await browser.setWindowSize(1024, 700);
    await browser.pause(300);
    const overflow = await browser.execute(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBe(0);
    await screenshot('27-pack-1024px');
    await browser.setWindowSize(1366, 860);
  });

  it('o painel de detalhes rola por dentro, até o fim, sem passar da janela', async () => {
    try {
      await browser.setWindowSize(1280, 800);
      await closeOverlay();
      await modRow('Sodium').$('button=Sodium').click();
      await $('[role="dialog"]').waitForDisplayed();
      // Espera os detalhes da fonte: a descrição e a versão mudam a altura do conteúdo.
      await browser.waitUntil(async () => {
        const text = await fullText('[role="dialog"]');
        return text.includes('Descrição completa') && text.includes('mc1.21.1-0.8.13-fabric');
      });

      // Na janela padrão, tudo fechado, o conteúdo já não cabe: é o caso que não rolava.
      const closed = await drawerMetrics();
      expect(closed.content).toBeGreaterThan(closed.visible);
      await expectDrawerScrollsInside();
      await setDisclosure('Mais opções', true);
      await expectDrawerScrollsInside();
      await setDisclosure('Mais opções', false);
      await setDisclosure('Descrição completa', true);
      await expectDrawerScrollsInside();
      await setDisclosure('Descrição completa', false);

      // Janela alta: fechado pode caber; aberto, não.
      await browser.setWindowSize(1920, 1080);
      await expectDrawerScrollsInside();
      await setDisclosure('Mais opções', true);
      await expectDrawerScrollsInside();
      await closeOverlay();
    } finally {
      await browser.setWindowSize(1366, 860);
    }
  });
});
