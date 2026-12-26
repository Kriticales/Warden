/**
 * Seção Configs no app real (C-02; SPEC T12), com o packwiz de verdade. O pack é o que o packwiz
 * real gerou para o Fabric 1.21.1 (`crates/warden-packwiz/tests/fixtures/packwiz-output/
 * fabric-1.21.1`): tem `config/exemplo.properties` e um `options.txt` no índice.
 *
 * - ADR-0067: o `options.txt` do pack é pessoal; ao abrir o pack o Warden avisa e, com "Tirar do
 *   pack e guardar aqui", ele sai do pack e do índice.
 * - A árvore mostra os arquivos do pack (sem o `pack.toml` e o `index.toml`); abrir um arquivo põe o caminho na URL e o texto no editor.
 * - CA-T12-01: abrir e salvar sem mudanças não toca no disco (Salvar fica desabilitado).
 * - Salvar mostra as diferenças, grava só o que mudou (o resto, byte a byte) e o `index.toml`
 *   passa a ter o hash novo (a gravação passa pelo `packwiz refresh`).
 * - CA-T12-05: depois de salvar não sobra `.bak` nem `.warden-tmp` na pasta do pack.
 * - CA-T12-03: arquivo alterado por fora → o aviso aparece e nada é gravado sem escolha.
 * - Alterações não salvas: trocar de arquivo pede confirmação.
 * - Ctrl+S com o foco no editor salva uma vez (o atalho sobe do CodeMirror até a janela).
 * - CA-T12-16 (ADR-0172): pelo ⋯ da árvore, trazer para o pack e tirar do pack um arquivo e trazer
 *   uma pasta. A instância de teste é só a pasta com as configs, criada aqui: nenhum jogo roda.
 *
 * Com `WARDEN_E2E_SCREENSHOTS=<pasta>`, grava as capturas das telas.
 */
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';

import { $, browser, expect } from '@wdio/globals';

import { dismissToasts } from './toasts';
import { openOrImport } from './open-or-import';
import { columnProblems, resizeTo } from './steps';

const require = createRequire(import.meta.url);
const AXE_SOURCE = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');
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
const PACK = join(DATA_ROOT, 'fora', 'pack-configs');
const CONFIG = join(PACK, 'config', 'exemplo.properties');
const OTHER = join(PACK, 'config', 'outra.properties');
const SETTINGS_FILE = join(DATA_ROOT, 'config', 'settings.json');
const REGISTRY_FILE = join(DATA_ROOT, 'config', 'packs.json');

/** A pasta da instância de teste do pack aberto (o único registrado neste spec). */
function instanceDir(): string {
  const registry = JSON.parse(readFileSync(REGISTRY_FILE, 'utf8')) as { packs: { id: string }[] };
  const id = registry.packs[0]?.id;
  if (!id) throw new Error('nenhum pack registrado');
  return join(DATA_ROOT, 'data', 'instances', id);
}

/** Abre o ⋯ da linha da árvore e escolhe a ação. */
async function choose(tree: string, row: string, action: string): Promise<void> {
  await dismissToasts();
  const item = $(`[role="tree"][aria-label="${tree}"]`).$(`[role="treeitem"]*=${row}`);
  await item.waitForDisplayed();
  // O ⋯ aparece com o mouse na linha.
  await item.moveTo();
  await item.$('button[aria-haspopup="menu"]').click();
  const option = $(`[role="menuitem"]*=${action}`);
  await option.waitForDisplayed();
  await option.click();
}

async function waitRow(tree: string, row: string): Promise<void> {
  await $(`[role="tree"][aria-label="${tree}"]`)
    .$(`[role="treeitem"]*=${row}`)
    .waitForDisplayed({ timeout: 30_000 });
}

async function screenshot(name: string): Promise<void> {
  if (!SCREENSHOTS) return;
  mkdirSync(SCREENSHOTS, { recursive: true });
  await browser.execute(() => {
    for (const close of document.querySelectorAll<HTMLButtonElement>('.toast button:last-child')) {
      close.click();
    }
  });
  await browser.pause(400);
  await browser.saveScreenshot(join(SCREENSHOTS, `${name}.png`));
}

interface AxeViolation {
  id: string;
  impact: string | null;
  help: string;
}

async function seriousViolations(): Promise<string[]> {
  await browser.execute(AXE_SOURCE);
  const violations = await browser.execute(async () => {
    const { axe } = window as unknown as {
      axe: { run: (options: object) => Promise<{ violations: AxeViolation[] }> };
    };
    try {
      return (await axe.run({ resultTypes: ['violations'] })).violations;
    } catch {
      const failed: AxeViolation = {
        id: 'axe-falhou',
        impact: 'critical',
        help: 'o axe não rodou',
      };
      return [failed];
    }
  });
  return violations
    .filter((v) => v.impact === 'serious' || v.impact === 'critical')
    .map((v) => `${v.id}: ${v.help}`);
}

/** Todos os arquivos da pasta do pack, para conferir que nada sobrou. */
function allFiles(dir: string): string[] {
  const out: string[] = [];
  const walk = (current: string) => {
    for (const entry of readdirSync(current)) {
      const path = join(current, entry);
      if (statSync(path).isDirectory()) walk(path);
      else out.push(path);
    }
  };
  walk(dir);
  return out;
}

/** Acrescenta texto ao fim do documento do CodeMirror aberto (digitação real no editor). */
async function typeAtEnd(text: string): Promise<void> {
  const content = $('.cm-content');
  // O aviso de "salvo" da etapa anterior fica sobre o editor.
  await dismissToasts();
  await content.click();
  await browser.keys(['Control', 'End']);
  await browser.keys(text.split(''));
}

/**
 * A barra do editor aberto, com o arquivo alterado: quanto do nome do arquivo fica cortado e a
 * distância, na vertical, do centro do Salvar ao do par Formulário/Texto e ao do botão logo antes
 * dele, Desfazer as alterações (as alturas são diferentes, então o topo não serve para saber se
 * estão na mesma linha). Mede depois de as fontes carregarem.
 */
async function editorBar(): Promise<{
  nameCut: number;
  saveToMode: number;
  saveToDiscard: number;
} | null> {
  return browser.execute(async () => {
    await document.fonts.ready;
    const bar = document.querySelector('.cfg-editor > .cfg-edhead');
    const name = bar?.querySelector('.cfg-edhead__name');
    const mode = bar?.querySelector('.segmented');
    const save = bar?.querySelector('.btn--primary');
    const discard = save?.previousElementSibling;
    if (!name || !mode || !save || !discard) return null;
    const middle = (element: Element) => {
      const box = element.getBoundingClientRect();
      return box.top + box.height / 2;
    };
    return {
      nameCut: name.scrollWidth - name.clientWidth,
      saveToMode: Math.abs(middle(save) - middle(mode)),
      saveToDiscard: Math.abs(middle(save) - middle(discard)),
    };
  });
}

async function waitToast(text: string): Promise<void> {
  let seen = '';
  await browser.waitUntil(
    async () => {
      seen = await browser.execute(() =>
        Array.from(document.querySelectorAll('.toast'))
          .map((toast) => toast.textContent)
          .join(' | '),
      );
      return seen.includes(text);
    },
    { timeout: 30_000, timeoutMsg: `aviso "${text}" não apareceu (avisos: ${seen})` },
  );
}

describe('Configs (C-02; T12)', () => {
  before(async () => {
    rmSync(PACK, { recursive: true, force: true });
    mkdirSync(join(DATA_ROOT, 'fora'), { recursive: true });
    cpSync(FIXTURE, PACK, { recursive: true });
    writeFileSync(OTHER, 'outra=1\n');
    writeFileSync(PICK_FILE, '');
    mkdirSync(join(DATA_ROOT, 'config'), { recursive: true });
    writeFileSync(SETTINGS_FILE, '{ "schemaVersion": 1 }\n');
    await browser.reloadSession();
    await browser.setWindowSize(1366, 860);
  });

  after(() => {
    // Os outros specs (o do Testar) contam com uma instância só em `instances/`.
    if (existsSync(REGISTRY_FILE)) rmSync(instanceDir(), { recursive: true, force: true });
    rmSync(SETTINGS_FILE, { force: true });
    rmSync(REGISTRY_FILE, { force: true });
  });

  it('abre o pack, mostra a árvore e abre o arquivo no editor; axe', async () => {
    await $('h2=Você ainda não tem packs').waitForDisplayed();
    writeFileSync(PICK_FILE, PACK);
    await openOrImport();
    await $('[role="dialog"]').$('h2=Abrir pack').waitForDisplayed();
    await $('button=Abrir pack').click();
    await $('h1=Mods').waitForDisplayed({ timeout: 60_000 });

    // O fixture leva um options.txt no pack: o aviso das configs pessoais pergunta antes.
    const migrate = $('section.pack-migrate*=O options.txt agora fica só neste computador');
    await migrate.waitForDisplayed({ timeout: 30_000 });
    expect(existsSync(join(PACK, 'options.txt'))).toBe(true);
    await screenshot('39-configs-migracao');
    expect(await seriousViolations()).toEqual([]);
    await migrate.$('button=Tirar do pack e guardar aqui').click();
    await waitToast('1 arquivo saiu do pack e ficou guardado neste computador.');
    expect(existsSync(join(PACK, 'options.txt'))).toBe(false);
    expect(readFileSync(join(PACK, 'index.toml'), 'utf8')).not.toContain('options.txt');

    await $('nav[aria-label="Seções do pack"]').$('a*=Configs').click();
    await $('h1=Configs').waitForDisplayed();
    const tree = $('[role="tree"]');
    await tree.waitForDisplayed();
    // `textContent`: confere os nomes mesmo que a árvore ainda esteja rolando.
    await expect(tree).toHaveElementProperty(
      'textContent',
      expect.stringContaining('exemplo.properties'),
    );
    // O que o packwiz gerencia não aparece, nem o options.txt (agora pessoal).
    const names = await tree.getProperty('textContent');
    expect(String(names)).not.toContain('options.txt');
    expect(String(names)).not.toContain('pack.toml');
    expect(String(names)).not.toContain('index.toml');

    await tree.$('[role="treeitem"]*=exemplo.properties').click();
    await $('.cm-content').waitForDisplayed({ timeout: 30_000 });
    await expect($('.cm-content')).toHaveText(expect.stringContaining('chave=valor'));
    // Abrir e não mudar nada: nada para salvar (CA-T12-01).
    await expect($('button=Salvar')).toBeDisabled();
    await screenshot('40-configs');
    expect(await seriousViolations()).toEqual([]);
  });

  it('salva mostrando as diferenças; só o que mudou é gravado e nada sobra na pasta (CA-T12-05)', async () => {
    const before = readFileSync(CONFIG, 'utf8');
    await typeAtEnd('nova=1');
    await expect($('.editor__foot')).toHaveText(expect.stringContaining('ainda não salva'));
    // Com Detalhes aberto e todos os botões na barra (Desfazer as alterações só existe agora), o
    // nome aparece inteiro e, onde há largura, o Salvar fica na mesma linha dos outros botões. O
    // menu do pack aberto ocupa 152 px a mais que o recolhido de antes (ADR-0201): a barra que
    // cabia numa linha em 1366 px cabe agora em 1518.
    await resizeTo(1518);
    await expect($('.cfgx--det')).toBeDisplayed();
    await expect($('button=Desfazer as alterações')).toBeDisplayed();
    const bar = await editorBar();
    expect(bar).not.toBeNull();
    expect(bar?.nameCut).toBeLessThanOrEqual(1);
    expect(bar?.saveToMode).toBeLessThanOrEqual(3);
    // Em 1366 px e na largura com que o app abre (1280 px), a barra usa duas linhas; o Salvar
    // continua com os outros botões, e não sozinho numa linha.
    for (const width of [1280, 1366]) {
      await resizeTo(width);
      await expect($('.cfgx--det')).toBeDisplayed();
      const narrower = await editorBar();
      expect(narrower).not.toBeNull();
      expect(narrower?.nameCut).toBeLessThanOrEqual(1);
      expect(narrower?.saveToDiscard).toBeLessThanOrEqual(3);
    }
    await $('button=Salvar').click();
    const dialog = $('[role="dialog"]*=Salvar exemplo.properties?');
    await dialog.waitForDisplayed();
    await expect(dialog).toHaveText(expect.stringContaining('nova=1'));
    // Ainda nada no disco: o diálogo é só a pré-visualização.
    expect(readFileSync(CONFIG, 'utf8')).toBe(before);
    await screenshot('41-configs-diferencas');
    await dialog.$('button=Salvar').click();
    await waitToast('exemplo.properties salvo.');

    expect(readFileSync(CONFIG, 'utf8')).toBe(`${before}nova=1`);
    expect(readFileSync(join(PACK, 'index.toml'), 'utf8')).toContain('exemplo.properties');
    const leftovers = allFiles(PACK).filter((path) => /\.(bak|warden-tmp)$/i.test(path));
    expect(leftovers).toEqual([]);
    expect(existsSync(`${CONFIG}.bak`)).toBe(false);
  });

  it('CA-T12-03: arquivo alterado por fora → aviso, e nada é gravado sem escolha', async () => {
    await typeAtEnd('\nmeu=2');
    const outside = 'chave=de-fora\n';
    writeFileSync(CONFIG, outside);
    await $('button=Salvar').click();
    await $('[role="dialog"]*=Salvar exemplo.properties?').$('button=Salvar').click();

    await browser.waitUntil(async () => await $('.cfg-editor .alert--danger').isExisting(), {
      timeout: 30_000,
      timeoutMsg: `o aviso de alteração externa não apareceu; tela: ${await $('main').getText()}`,
    });
    await expect($('.cfg-editor .alert--danger')).toHaveText(
      expect.stringContaining('Este arquivo foi alterado fora do Warden.'),
    );
    expect(readFileSync(CONFIG, 'utf8')).toBe(outside);
    await screenshot('42-configs-conflito');

    // Recarregar descarta o texto da pessoa e mostra o do disco.
    await $('button=Recarregar').click();
    await $('[role="alertdialog"]').$('button=Recarregar e descartar').click();
    await expect($('.cm-content')).toHaveText(expect.stringContaining('chave=de-fora'));
    expect(readFileSync(CONFIG, 'utf8')).toBe(outside);
  });

  it('trocar de arquivo com alterações não salvas pede confirmação', async () => {
    await typeAtEnd('x=9');
    await $('[role="treeitem"]*=outra.properties').click();
    const ask = $('[role="alertdialog"]*=Sair sem salvar?');
    await ask.waitForDisplayed();
    await screenshot('43-configs-sair');
    await ask.$('button=Continuar editando').click();
    await expect($('h1=Configs')).toBeDisplayed();
    await expect($('.cm-content')).toHaveText(expect.stringContaining('x=9'));

    await $('[role="treeitem"]*=outra.properties').click();
    await $('[role="alertdialog"]*=Sair sem salvar?').$('button=Descartar alterações').click();
    // `textContent`: o caminho pode estar cortado com reticências na barra estreita.
    await expect($('.editor__file')).toHaveElementProperty(
      'textContent',
      'config/outra.properties',
    );
    expect(readFileSync(CONFIG, 'utf8')).toBe('chave=de-fora\n');
  });

  it('Ctrl+S com o foco no editor salva uma vez, sem conflito', async () => {
    await $('[role="treeitem"]*=exemplo.properties').click();
    await expect($('.editor__file')).toHaveElementProperty(
      'textContent',
      'config/exemplo.properties',
    );
    await typeAtEnd('atalho=1');
    await browser.keys(['Control', 's']);
    const dialog = $('[role="dialog"]*=Salvar exemplo.properties?');
    await dialog.waitForDisplayed();
    await dialog.$('button=Salvar').click();
    // O aviso de "salvo" do teste anterior pode ainda estar na tela: espera o rodapé.
    await expect($('.editor__foot')).toHaveText(expect.stringContaining('Sem alterações'));
    expect(readFileSync(CONFIG, 'utf8')).toBe('chave=de-fora\natalho=1');
    expect(await $('.cfg-editor .alert--danger').isExisting()).toBe(false);
  });

  it('em 1024 px, com o menu do pack e Detalhes abertos, as três colunas cabem na janela', async () => {
    await resizeTo(1024);
    await expect($('.cfgx--det')).toBeDisplayed();
    expect(
      await columnProblems([
        { selector: 'nav[aria-label="Seções do pack"]', min: 200 },
        { selector: '.cfgx__nav', min: 240 },
        { selector: '.cfgx__main', min: 300 },
        { selector: '.cfgx__det', min: 230 },
      ]),
    ).toEqual([]);
    await screenshot('44-configs-1024');
    await resizeTo(1366);
  });

  it('CA-T12-16: pelo menu da árvore, traz e tira do pack um arquivo e traz uma pasta', async () => {
    const inPack = 'Configs que estão no pack';
    const onlyTest = 'Configs que estão só no teste';
    const game = join(instanceDir(), 'minecraft');
    const index = () => readFileSync(join(PACK, 'index.toml'), 'utf8');
    mkdirSync(join(game, 'config', 'pasta-do-jogo'), { recursive: true });
    writeFileSync(join(game, 'config', 'do-jogo.properties'), 'a=1\n');
    writeFileSync(join(game, 'config', 'pasta-do-jogo', 'um.properties'), 'um=1\n');
    writeFileSync(join(game, 'config', 'pasta-do-jogo', 'dois.properties'), 'dois=2\n');
    await $('button*=Reler os arquivos').click();
    const testView = $('[role="radio"]*=Do teste local');
    await expect(testView).not.toHaveAttribute('aria-disabled', 'true');
    await testView.click();

    await choose(onlyTest, 'do-jogo.properties', 'Trazer para o pack');
    await waitToast('do-jogo.properties foi para o pack.');
    await waitRow(inPack, 'do-jogo.properties');
    expect(readFileSync(join(PACK, 'config', 'do-jogo.properties'), 'utf8')).toBe('a=1\n');
    expect(index()).toContain('do-jogo.properties');

    await choose(inPack, 'do-jogo.properties', 'Tirar do pack…');
    const takeOut = $('[role="alertdialog"]*=Tirar do-jogo.properties do pack?');
    await takeOut.waitForDisplayed();
    expect(existsSync(join(PACK, 'config', 'do-jogo.properties'))).toBe(true);
    await screenshot('44-configs-tirar-do-pack');
    await takeOut.$('button=Tirar do pack').click();
    await waitToast('do-jogo.properties saiu do pack e continua no teste local.');
    await waitRow(onlyTest, 'do-jogo.properties');
    expect(existsSync(join(PACK, 'config', 'do-jogo.properties'))).toBe(false);
    expect(index()).not.toContain('do-jogo.properties');
    expect(readFileSync(join(game, 'config', 'do-jogo.properties'), 'utf8')).toBe('a=1\n');

    await choose(onlyTest, 'pasta-do-jogo', 'Trazer a pasta para o pack…');
    const bring = $('[role="alertdialog"]*=Trazer 2 arquivos de config/pasta-do-jogo');
    await bring.waitForDisplayed();
    await bring.$('button=Trazer para o pack').click();
    await waitToast('2 arquivos foram para o pack.');
    await waitRow(inPack, 'pasta-do-jogo');
    expect(readFileSync(join(PACK, 'config', 'pasta-do-jogo', 'um.properties'), 'utf8')).toBe(
      'um=1\n',
    );
    expect(index()).toContain('pasta-do-jogo/dois.properties');
    await screenshot('45-configs-pasta-trazida');
  });
});
