/**
 * Meus packs, Criar pack e Abrir pack no app real (P1-07; SPEC T02, T03 e T04), com o packwiz
 * de verdade, o git de verdade e o catálogo pelas respostas gravadas (servidor de fixtures).
 * Criar pack e Abrir pack são diálogos por cima de Meus packs (decisão D38).
 *
 * - Criar pack Forge 1.20.1 pelo assistente: em 1.20.1 o NeoForge vem marcado como
 *   "Recomendado" (D39) e a ordem é NeoForge, Forge, Fabric, Quilt, Nenhum; escolhido o Forge, a
 *   pasta tem `pack.toml` com as versões escolhidas e o repositório git, e o pack abre. Sem versão dos mods iniciais para Forge no servidor
 *   simulado, a etapa "Mods iniciais" mostra os dois sem versão e o pack nasce sem mods.
 * - Criar pack Fabric 1.21.1 com a etapa "Mods iniciais" (P1-18; CA-T03-07): spark e Crash
 *   Assistant vêm marcados com a versão; desmarcar o spark grava só o Crash Assistant, com a
 *   config inicial e `[player-tools]`, e nada do spark nem da Fabric API que viria com ele.
 * - Abrir um pack packwiz com três arquivos que não deveriam ir para os jogadores: "Limpar"
 *   apaga os três (CA-T04-01) e registra o pack com `.warden/project.toml`.
 * - Pasta renomeada por fora vira "Pasta não encontrada"; "Localizar…" com a pasta nova
 *   restaura a linha (CA-T02-02).
 * - "Remover da lista" não muda nenhum arquivo (hash da pasta antes e depois; CA-T02-03).
 *
 * O diálogo nativo de pasta, que o WebDriver não alcança, é trocado pelo arquivo de
 * `WARDEN_E2E_PICK_FOLDER` (`wdio.conf.ts`). Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as
 * capturas das telas.
 */
import { createHash } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { join, relative } from 'node:path';

import { $, $$, browser, expect } from '@wdio/globals';

import { seriousViolations } from './axe';
import { openOrImport } from './open-or-import';
import { chooseLoader } from './steps';
import { dismissToasts } from './toasts';

const SCREENSHOTS = process.env.WARDEN_E2E_SCREENSHOTS;

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} ausente: rode pelo wdio.conf.ts`);
  return value;
}

const DATA_ROOT = env('WARDEN_E2E_DATA_ROOT');
const PICK_FILE = env('WARDEN_E2E_PICK_FOLDER');
const OLD_PACK = join(DATA_ROOT, 'fora', 'pack-antigo');
const MOVED_PACK = join(DATA_ROOT, 'fora', 'pack-antigo-movido');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await browser.pause(250);
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

/** Um ULID válido e único por número (identificador de pack). */
function ulid(n: number): string {
  let tail = '';
  let rest = n;
  for (let index = 0; index < 8; index += 1) {
    tail = (CROCKFORD[rest % 32] ?? '0') + tail;
    rest = Math.floor(rest / 32);
  }
  return `01JB${'0'.repeat(14)}${tail}`;
}

/** O que o "diálogo" de pasta vai devolver na próxima escolha. */
function pickNext(folder: string): void {
  writeFileSync(PICK_FILE, folder);
}

/** Um pack packwiz NeoForge 1.20.1 com três arquivos que não deveriam ir para os jogadores. */
function writeOldPack(dir: string): void {
  mkdirSync(join(dir, 'config'), { recursive: true });
  writeFileSync(join(dir, 'index.toml'), 'hash-format = "sha256"\n');
  writeFileSync(
    join(dir, 'pack.toml'),
    [
      'name = "Pack Antigo"',
      'author = "Teste"',
      'version = "1.2.0"',
      'pack-format = "packwiz:1.1.0"',
      '',
      '[index]',
      'file = "index.toml"',
      'hash-format = "sha256"',
      '',
      '[versions]',
      'minecraft = "1.20.1"',
      'neoforge = "47.1.106"',
      '',
    ].join('\n'),
  );
  writeFileSync(join(dir, 'config', 'x.toml.bak'), 'antigo = true\n');
  writeFileSync(join(dir, 'packwiz-installer-bootstrap.jar'), 'não é um jar de verdade');
  writeFileSync(join(dir, '.packwiz.toml'), '# arquivo de outro programa\n');
}

/** Hash de todos os arquivos de uma pasta (caminho + conteúdo), para "nada mudou". */
function folderHash(dir: string): string {
  const hash = createHash('sha256');
  const walk = (current: string) => {
    for (const entry of readdirSync(current).sort()) {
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

async function backToList(): Promise<void> {
  // "← Meus packs" fica na barra do app ou, dentro de um pack (P1-08), no cabeçalho do pack.
  await $('header.topbar, header.packhead').$('a*=Meus packs').click();
  await $('h1=Meus packs').waitForDisplayed();
}

/** Um item do menu aberto, pelo texto. */
function menuItem(text: string) {
  return $('[role="menu"]').$(`div*=${text}`);
}

/** O diálogo Criar pack (D38). */
const wizard = () => $('[role="dialog"]');

/** Clica no botão primário do assistente ("Próximo" ou "Criar pack"), no rodapé do diálogo. */
async function wizardNext(label = 'Próximo'): Promise<void> {
  const button = wizard().$('.dialog__foot').$(`button*=${label}`);
  await button.waitForEnabled();
  await button.click();
}

describe('Meus packs, Criar pack e Abrir pack', () => {
  before(async () => {
    writeOldPack(OLD_PACK);
    pickNext('');
    // Sem settings.json o app abre na primeira execução (P1-13, coberta em settings.e2e.ts):
    // grava as configurações padrão e reabre o app (sessão nova = processo novo).
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    // Devolve a pasta de dados sem configurações e sem packs registrados: o settings.e2e.ts,
    // que roda depois (ordem alfabética), começa pela primeira execução.
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(join(DATA_ROOT, 'config', 'packs.json'), { force: true });
  });

  it('abre em Meus packs vazio, sem violação séria do axe', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    await screenshot('01-meus-packs-vazio');
    const violations = await seriousViolations();
    expect(violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
  });

  it('cria um pack Forge 1.20.1 pelo assistente, com o catálogo de versões', async () => {
    await $('button=Criar pack').click();
    await wizard().$('h2=Criar pack').waitForDisplayed();
    // Diálogo por cima de Meus packs, não uma tela própria.
    await expect($('h1=Meus packs')).toExist();
    const nameId = await $('label=Nome do pack').getAttribute('for');
    await $(`[id="${nameId ?? ''}"]`).setValue('Vale Sereno');
    // A pasta acompanha o nome, dentro da pasta dos packs.
    const folder = $('input.input--mono');
    await browser.waitUntil(async () => (await folder.getValue()).endsWith('vale-sereno'));
    await screenshot('02-criar-nome-e-pasta');
    await wizardNext();

    const search = wizard().$('input[type="search"]');
    await search.waitForDisplayed();
    await screenshot('03-criar-versao-do-minecraft');
    await search.setValue('1.20.1');
    await $('label.check*=1.20.1').click();
    await wizardNext();

    // NeoForge > Forge > Fabric > outros > vanilla (D39): o NeoForge é o recomendado e vem marcado.
    const neoforge = $('.choice--split*=NeoForge');
    await neoforge.waitForDisplayed();
    await browser.waitUntil(() => neoforge.$('input').isSelected());
    await expect(neoforge.$('span.tag=Recomendado')).toBeDisplayed();
    await expect($$('span.tag=Recomendado')).toBeElementsArrayOfSize(1);
    const titles = await $$('.choice .choice__title').map((title) => title.getText());
    expect(titles).toEqual(['NeoForge', 'Forge', 'Fabric', 'Quilt', 'Nenhum (vanilla)']);
    await screenshot('04-criar-loader');
    const violations = await seriousViolations();
    expect(violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
    await $('span.choice__title=Forge').click();
    const forge = $(
      '//div[contains(@class,"choice--split")][.//span[@class="choice__title" and normalize-space()="Forge"]]',
    );
    await browser.waitUntil(() => forge.$('input').isSelected());
    await wizardNext();

    // Etapa "Mods iniciais" (P1-18): o servidor simulado só tem versões para Fabric 1.21.1, então
    // spark e Crash Assistant aparecem sem versão para este pack, desmarcados e desabilitados.
    await $('legend*=Recomendados para Minecraft 1.20.1 com Forge').waitForDisplayed();
    for (const name of ['spark', 'Crash Assistant']) {
      const box = $(`input[aria-label="Adicionar ${name}"]`);
      await expect(box).toBeDisabled();
      await expect(box).not.toBeSelected();
    }
    await expect($$('span.tag=Sem versão para este pack')).toBeElementsArrayOfSize(2);
    await screenshot('05-criar-mods-iniciais-sem-versao');
    await wizardNext();

    await $('.packcard__meta*=Minecraft 1.20.1 · Forge').waitForDisplayed();
    await expect($('.checklist').$('li*=Nenhum mod inicial')).toBeDisplayed();
    await screenshot('05-criar-resumo');
    await wizardNext('Criar pack');

    await $('h1=Vale Sereno').waitForDisplayed({ timeout: 60_000 });
    const created = join(DATA_ROOT, 'packs', 'vale-sereno');
    const manifest = readFileSync(join(created, 'pack.toml'), 'utf8');
    expect(manifest).toContain('minecraft = "1.20.1"');
    expect(manifest).toMatch(/forge = "47\.[\d.]+"/);
    expect(existsSync(join(created, '.git'))).toBe(true);
    expect(existsSync(join(created, '.warden', 'project.toml'))).toBe(true);
    // Nenhum mod inicial: o pack nasce sem nenhum `.pw.toml`.
    expect(existsSync(join(created, 'mods'))).toBe(false);
    await screenshot('06-pack-criado');
  });

  it('abre um pack packwiz existente e limpa os três arquivos (CA-T04-01)', async () => {
    await backToList();
    pickNext(OLD_PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    await $('h2*=3 arquivos não deveriam ir para quem joga o pack').waitForDisplayed();
    await expect($('td.path*=config/x.toml.bak')).toExist();
    await expect($('td.path*=packwiz-installer-bootstrap.jar')).toExist();
    await expect($('td.path*=.packwiz.toml')).toExist();
    // Verificar não escreve nada.
    expect(existsSync(join(OLD_PACK, '.warden'))).toBe(false);
    await screenshot('07-abrir-pack-higiene');
    const violations = await seriousViolations();
    expect(violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);

    await $('button=Limpar 3 arquivos e abrir').click();
    await $('h1=Pack Antigo').waitForDisplayed({ timeout: 60_000 });
    expect(existsSync(join(OLD_PACK, 'config', 'x.toml.bak'))).toBe(false);
    expect(existsSync(join(OLD_PACK, 'packwiz-installer-bootstrap.jar'))).toBe(false);
    expect(existsSync(join(OLD_PACK, '.packwiz.toml'))).toBe(false);
    expect(existsSync(join(OLD_PACK, '.warden', 'project.toml'))).toBe(true);
    expect(readFileSync(join(OLD_PACK, '.packwizignore'), 'utf8')).toContain('/.warden/');
  });

  it('lista os dois packs com versões e o menu ⋯', async () => {
    await backToList();
    await expect($$('tr.packrow')).toBeElementsArrayOfSize(2);
    // `innerText`: o `getText` do driver do WebKitGTK omite todo elemento com `overflow: hidden`
    // que só tem texto (o nome e as versões, cortados com reticências), embora ele apareça.
    await expect($('tr.packrow*=Vale Sereno')).toHaveElementProperty(
      'innerText',
      expect.stringContaining('Minecraft 1.20.1 · Forge'),
    );
    await expect($('tr.packrow*=Pack Antigo')).toHaveElementProperty(
      'innerText',
      expect.stringContaining('Minecraft 1.20.1 · NeoForge 47.1.106'),
    );
    await screenshot('08-meus-packs');
    await $('button*=Mais ações para Vale Sereno').click();
    await $('[role="menu"]').waitForDisplayed();
    await screenshot('09-meus-packs-menu');
    await browser.keys('Escape');
    await $('[role="menu"]').waitForDisplayed({ reverse: true });
  });

  it('pasta renomeada por fora vira "Pasta não encontrada"; Localizar… restaura (CA-T02-02)', async () => {
    renameSync(OLD_PACK, MOVED_PACK);
    await browser.refresh();
    await $('h1=Meus packs').waitForDisplayed();
    const missing = $('tr.packrow--missing*=Pasta não encontrada');
    await missing.waitForDisplayed();
    await screenshot('10-pasta-nao-encontrada');
    pickNext(MOVED_PACK);
    await missing.$('button=Localizar…').click();
    await $('button[aria-label="Abrir Pack Antigo"]').waitForDisplayed();
    await expect($('tr.packrow--missing')).not.toExist();
  });

  it('"Remover da lista" não muda nenhum arquivo (CA-T02-03)', async () => {
    const before = folderHash(MOVED_PACK);
    await $('button*=Mais ações para Pack Antigo').click();
    await menuItem('Remover da lista').click();
    const dialog = $('[role="alertdialog"]');
    await dialog.waitForDisplayed();
    await screenshot('11-remover-da-lista');
    await dialog.$('button=Remover da lista').click();
    await $('button[aria-label="Abrir Pack Antigo"]').waitForDisplayed({ reverse: true });
    expect(folderHash(MOVED_PACK)).toBe(before);
    await expect($$('tr.packrow')).toBeElementsArrayOfSize(1);
  });

  it('em 1024 px (largura mínima) a lista não estoura na horizontal', async () => {
    await browser.setWindowSize(1024, 700);
    await browser.pause(300);
    const overflow = await browser.execute(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBe(0);
    await screenshot('12-meus-packs-1024');
  });

  it('CA-T02-01: com 50 packs registrados, a lista aparece em menos de 1 s', async () => {
    // Registra 50 packs no packs.json e reabre o app (nova sessão = novo processo).
    const registryFile = join(DATA_ROOT, 'config', 'packs.json');
    const registry = JSON.parse(readFileSync(registryFile, 'utf8')) as {
      packs: { id: string; name: string; path: string }[];
    };
    for (let index = 1; index <= 50; index += 1) {
      const dir = join(DATA_ROOT, 'cinquenta', `pack-${String(index)}`);
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, 'index.toml'), 'hash-format = "sha256"\n');
      writeFileSync(
        join(dir, 'pack.toml'),
        [
          `name = "Pack ${String(index)}"`,
          'pack-format = "packwiz:1.1.0"',
          '',
          '[index]',
          'file = "index.toml"',
          'hash-format = "sha256"',
          '',
          '[versions]',
          'minecraft = "1.20.1"',
          '',
        ].join('\n'),
      );
      registry.packs.push({ id: ulid(index), name: `Pack ${String(index)}`, path: dir });
    }
    writeFileSync(registryFile, JSON.stringify(registry, null, 2));
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
    // O primeiro carregamento inclui a partida do WebView. Em cada amostra, uma página nova
    // esvazia o cache da consulta; o relógio do próprio WebView começa no clique em Meus packs
    // e para quando as 51 linhas são desenhadas. A primeira amostra aquece o WebView.
    const measures: number[] = [];
    for (let index = 0; index < 6; index += 1) {
      await $('button[aria-label="Abrir Vale Sereno"]').click();
      await $('header.packhead').$('a*=Meus packs').waitForDisplayed();
      await browser.refresh();
      await $('header.packhead').$('a*=Meus packs').waitForDisplayed();
      const shownAtMs = await browser.execute(
        () =>
          new Promise<number>((resolve, reject) => {
            const back = Array.from(
              document.querySelectorAll<HTMLAnchorElement>('header.packhead a'),
            ).find((link) => link.textContent.includes('Meus packs'));
            if (!back) {
              reject(new Error('link Meus packs ausente'));
              return;
            }
            const started = performance.now();
            const deadline = window.setTimeout(() => {
              reject(new Error('51 packs não apareceram'));
            }, 15_000);
            const check = () => {
              if (document.querySelectorAll('tr.packrow').length >= 51) {
                window.clearTimeout(deadline);
                resolve(performance.now() - started);
              } else {
                requestAnimationFrame(check);
              }
            };
            back.click();
            requestAnimationFrame(check);
          }),
      );
      measures.push(shownAtMs);
    }
    const samples = measures.slice(1).sort((a, b) => a - b);
    const median = samples[2] ?? Number.POSITIVE_INFINITY;
    process.stdout.write(
      `CA-T02-01: lista com 51 packs, amostras ${measures.map((ms) => ms.toFixed(0)).join(', ')} ms; mediana sem a primeira ${median.toFixed(0)} ms\n`,
    );
    expect(median).toBeLessThan(1000);
    await screenshot('13-meus-packs-51');
  });

  it('Fabric 1.21.1: desmarcar o spark grava só o Crash Assistant, com a config (P1-18)', async () => {
    await $('button=Criar pack').click();
    await wizard().$('h2=Criar pack').waitForDisplayed();
    const nameId = await $('label=Nome do pack').getAttribute('for');
    await $(`[id="${nameId ?? ''}"]`).setValue('Bosque Fundo');
    const folder = $('input.input--mono');
    await browser.waitUntil(async () => (await folder.getValue()).endsWith('bosque-fundo'));
    await wizardNext();

    await wizard().$('input[type="search"]').waitForDisplayed();
    await wizard().$('input[type="search"]').setValue('1.21.1');
    await $('label.check=1.21.1').click();
    await wizardNext();

    await chooseLoader('Fabric');
    await wizardNext();

    // Spark e Crash Assistant chegam marcados (D16), com a versão que será usada; o spark traz a
    // Fabric API junto.
    await $('legend*=Recomendados para Minecraft 1.21.1 com Fabric').waitForDisplayed();
    const spark = $('input[aria-label="Adicionar spark"]');
    const crash = $('input[aria-label="Adicionar Crash Assistant"]');
    await browser.waitUntil(async () => (await spark.isSelected()) && (await crash.isSelected()));
    // As linhas de descrição têm `line-clamp` e o WebKitWebDriver não as conta como texto
    // visível: confere o `textContent`.
    const sparkRow = String(await $('.drow*=spark').getProperty('textContent'));
    expect(sparkRow).toContain('1.10.109-fabric');
    expect(sparkRow).toContain('Traz junto: Fabric API');
    const violations = await seriousViolations();
    expect(violations.map((v) => `${v.id}: ${v.help}`)).toEqual([]);
    await screenshot('14-criar-mods-iniciais');

    // Desmarcar e marcar de novo volta ao estado; desmarcar de vez tira o spark do pedido.
    await dismissToasts();
    await browser.execute(() =>
      document
        .querySelector('input[aria-label="Adicionar spark"]')
        ?.scrollIntoView({ block: 'center' }),
    );
    await spark.waitForClickable();
    await spark.click();
    await expect(spark).not.toBeSelected();
    await crash.waitForClickable();
    await crash.click();
    await expect(crash).not.toBeSelected();
    await crash.waitForClickable();
    await crash.click();
    await expect(crash).toBeSelected();
    await wizardNext();

    await $('.packcard__meta*=Minecraft 1.21.1 · Fabric').waitForDisplayed();
    await expect(
      $('.checklist').$(
        'span=Mods iniciais: Crash Assistant, com a config do Crash Assistant sem envio de dados ao autor',
      ),
    ).toBeDisplayed();
    await screenshot('15-criar-resumo-mods-iniciais');
    await wizardNext('Criar pack');

    await $('h1=Bosque Fundo').waitForDisplayed({ timeout: 60_000 });
    const created = join(DATA_ROOT, 'packs', 'bosque-fundo');
    const manifest = readFileSync(join(created, 'pack.toml'), 'utf8');
    expect(manifest).toContain('minecraft = "1.21.1"');
    expect(manifest).toMatch(/fabric = "[\d.]+"/);
    expect(existsSync(join(created, '.git'))).toBe(true);

    // Só o Crash Assistant entrou, pelo Modrinth, e está no índice.
    const mods = readdirSync(join(created, 'mods')).sort();
    expect(mods).toEqual(['crash-assistant.pw.toml']);
    const metafile = readFileSync(join(created, 'mods', 'crash-assistant.pw.toml'), 'utf8');
    expect(metafile).toContain('[update.modrinth]');
    expect(metafile).toContain('mod-id = "ix1qq8Ux"');
    expect(readFileSync(join(created, 'index.toml'), 'utf8')).toContain(
      'mods/crash-assistant.pw.toml',
    );
    // Ferramenta do jogador marcada e config inicial sem envio de dados ao autor.
    const project = readFileSync(join(created, '.warden', 'project.toml'), 'utf8');
    expect(project).toContain('[player-tools]');
    expect(project).toContain('crash-assistant = "mods/crash-assistant.pw.toml"');
    expect(project).not.toContain('spark');
    expect(existsSync(join(created, 'config', 'crash_assistant', 'config.toml'))).toBe(true);
    await screenshot('16-pack-criado-com-mods-iniciais');
  });
});
