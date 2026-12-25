/**
 * E2E com WebdriverIO + `tauri-driver` contra o app real, build de debug (QUALITY §4.1 e
 * §13.5).
 *
 * Antes: `cargo xtask e2e-driver` (driver nativo: `msedgedriver` da versão do WebView2 no
 * Windows, `WebKitWebDriver` no Linux) e `cargo tauri build --debug --no-bundle`. O script
 * `pnpm e2e` faz os dois.
 *
 * Isolamento (QUALITY §13.6): o app roda com `WARDEN_DATA_ROOT` e o cofre de teste em arquivo
 * (`WARDEN_SECRET_BACKEND=file:`) numa pasta temporária, apagada no fim, e com as APIs
 * externas apontadas para o servidor local de fixtures (`e2e/mock-server/`). Nada toca nas
 * pastas reais do Warden nem no cofre do Windows.
 */
import { spawn, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { createConnection } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { browser } from '@wdio/globals';

import { installerAvailable } from './e2e/mock-server/player';
import { startMockServer, type MockServer } from './e2e/mock-server/server';

const ROOT = resolve(import.meta.dirname, '..', '..');
const TARGET = process.env.CARGO_TARGET_DIR ?? join(ROOT, 'target');
const EXE = process.platform === 'win32' ? '.exe' : '';
/**
 * `WARDEN_E2E_PROFILE=release`: o build otimizado, compilado com as asserções de debug ligadas
 * (`CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true`), que ligam os ganchos dos E2E. Só as medidas
 * de desempenho dos Testes longos usam (A-04, `e2e/perf/`).
 */
const PROFILE = process.env.WARDEN_E2E_PROFILE === 'release' ? 'release' : 'debug';
const APPLICATION = join(TARGET, PROFILE, `warden-app${EXE}`);
const NATIVE_DRIVER_FILE = join(TARGET, 'e2e', 'native-driver.txt');
const DRIVER_PORT = 4444;
/** O jogo simulado dos testes da `warden-launcher` (Testar, L-04). */
const FAKE_GAME_DIR = join(ROOT, 'crates', 'warden-launcher', 'tests', 'fixtures', 'java');
/** O servidor simulado dos testes da `warden-server` (Testar como servidor, L-09). */
const FAKE_SERVER_DIR = join(ROOT, 'crates', 'warden-server', 'tests', 'fixtures', 'java');

let tauriDriver: ChildProcess | null = null;
let mockServer: MockServer | null = null;
let dataRoot: string | null = null;

function nativeDriver(): string {
  if (!existsSync(NATIVE_DRIVER_FILE)) {
    throw new Error('Driver nativo ausente: rode `cargo xtask e2e-driver` antes.');
  }
  return readFileSync(NATIVE_DRIVER_FILE, 'utf8').trim();
}

/**
 * O Java do jogo simulado (`WARDEN_TEST_JAVA` ou o de `JAVA_HOME`) e o major dele, lido do
 * arquivo `release`. Sem Java, o E2E do Testar avisa e pula.
 */
function testJava(): { java: string; major: string } | null {
  const explicit = process.env.WARDEN_TEST_JAVA;
  const home = process.env.JAVA_HOME;
  const java = explicit ?? (home ? join(home, 'bin', `java${EXE}`) : null);
  if (!java || !existsSync(java)) return null;
  let major = '17';
  try {
    const release = readFileSync(join(java, '..', '..', 'release'), 'utf8');
    const version = /^JAVA_VERSION="([^"]+)"/m.exec(release)?.[1] ?? '';
    const [first, second] = version.split('.');
    major = first === '1' ? (second ?? '8') : (first ?? '17');
  } catch {
    // Sem `release`: fica 17, o Java dos testes da CI.
  }
  return { java, major };
}

/** Espera o `tauri-driver` aceitar conexões. */
async function waitForPort(port: number, timeoutMs: number): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const open = await new Promise<boolean>((done) => {
      const socket = createConnection({ host: '127.0.0.1', port });
      socket.once('connect', () => {
        socket.end();
        done(true);
      });
      socket.once('error', () => {
        done(false);
      });
    });
    if (open) return;
    await new Promise((done) => setTimeout(done, 200));
  }
  throw new Error(`tauri-driver não abriu a porta ${String(port)}`);
}

/** Quanto do fim do log do app e dos pedidos ao servidor de fixtures o diagnóstico mostra. */
const DIAGNOSTIC_LOG_LINES = 80;
const DIAGNOSTIC_REQUESTS = 40;

/** O log mais novo do app (`logs/warden.AAAA-MM-DD.log`) dentro da pasta de dados do E2E. */
function newestAppLog(root: string): string | null {
  const found: { path: string; modified: number }[] = [];
  const visit = (dir: string, depth: number) => {
    let entries: string[];
    try {
      entries = readdirSync(dir);
    } catch {
      return;
    }
    for (const entry of entries) {
      const path = join(dir, entry);
      try {
        const info = statSync(path);
        if (info.isDirectory()) {
          if (depth < 3 && entry !== 'EBWebView' && entry !== 'instances') visit(path, depth + 1);
        } else if (/^warden\..*\.log$/.test(entry)) {
          found.push({ path, modified: info.mtimeMs });
        }
      } catch {
        // Arquivo que sumiu no meio: segue.
      }
    }
  };
  visit(root, 0);
  found.sort((a, b) => b.modified - a.modified);
  return found[0]?.path ?? null;
}

/**
 * Diagnóstico de um teste que falhou, no log do job: o que a tela mostrava, o fim do log do app
 * e os últimos pedidos ao servidor de fixtures. Um estouro de tempo sozinho não diz em que
 * passo o app parou; com isto, o log da CI diz.
 */
async function reportFailure(title: string, duration: number): Promise<void> {
  const out = (line: string) => process.stdout.write(`[diagnóstico] ${line}\n`);
  out(`"${title}" falhou depois de ${String(Math.round(duration))} ms`);
  try {
    const text = await browser.execute(() => document.body.innerText);
    out(`tela:\n${text.slice(0, 4000)}`);
  } catch (error) {
    out(`tela indisponível: ${String(error)}`);
  }
  const root = process.env.WARDEN_E2E_DATA_ROOT;
  const log = root ? newestAppLog(root) : null;
  if (log) {
    const lines = readFileSync(log, 'utf8').split('\n');
    out(`fim de ${log}:\n${lines.slice(-DIAGNOSTIC_LOG_LINES).join('\n')}`);
  } else {
    out('log do app não encontrado');
  }
  const mockUrl = process.env.WARDEN_E2E_MOCK_URL;
  if (mockUrl) {
    try {
      const response = await fetch(`${mockUrl}/__requests`);
      const requests = (await response.json()) as string[];
      out(
        `últimos pedidos ao servidor de fixtures (${String(requests.length)} no total):\n${requests
          .slice(-DIAGNOSTIC_REQUESTS)
          .join('\n')}`,
      );
    } catch (error) {
      out(`servidor de fixtures indisponível: ${String(error)}`);
    }
  }
}

export const config: WebdriverIO.Config = {
  runner: 'local',
  specs: ['./e2e/**/*.e2e.ts'],
  maxInstances: 1,
  hostname: '127.0.0.1',
  port: DRIVER_PORT,
  capabilities: [
    {
      // O tauri-driver repassa ao driver nativo; o app é o "navegador".
      browserName: 'wry',
      'tauri:options': { application: APPLICATION },
      // O tauri-driver só fala o WebDriver clássico; com o BiDi o WebdriverIO procuraria os
      // elementos num contexto que não é o da janela do app.
      'wdio:enforceWebDriverClassic': true,
    } as WebdriverIO.Capabilities,
  ],
  logLevel: 'warn',
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 60_000 },
  waitforTimeout: 15_000,

  onPrepare: async () => {
    if (!existsSync(APPLICATION)) {
      throw new Error(
        PROFILE === 'release'
          ? `App ausente (${APPLICATION}): rode \`cargo tauri build --no-bundle\` com CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true.`
          : `App ausente (${APPLICATION}): rode \`cargo tauri build --debug --no-bundle\`.`,
      );
    }
    dataRoot = mkdtempSync(join(tmpdir(), 'warden-e2e-'));
    mockServer = await startMockServer();
    // Diálogo nativo de pasta (P1-07): o WebDriver não o alcança; no lugar dele, o app lê a
    // pasta escolhida deste arquivo, que os testes escrevem antes de cada escolha.
    const pickFolder = join(dataRoot, 'pasta-escolhida.txt');
    process.env.WARDEN_E2E_PICK_FOLDER = pickFolder;
    process.env.WARDEN_E2E_DATA_ROOT = dataRoot;
    // Testar (L-04): o jogo simulado no lugar do Minecraft, e o "Salvar em arquivo…" do
    // console pelo caminho escrito neste arquivo.
    const saveFile = join(dataRoot, 'arquivo-escolhido.txt');
    process.env.WARDEN_E2E_SAVE_FILE = saveFile;
    // Relatar problema (UI-02): o endereço que abriria no navegador vai para este arquivo.
    const openUrlFile = join(dataRoot, 'endereco-aberto.txt');
    process.env.WARDEN_E2E_OPEN_URL = openUrlFile;
    // Relatar problema (UI-03): o print copiado também vai para este arquivo (PAM).
    const captureFile = join(dataRoot, 'print-da-janela.pam');
    process.env.WARDEN_E2E_CAPTURE_FILE = captureFile;
    // Adicionar arquivo local (P1-11): o diálogo nativo de arquivos lê daqui (um por linha).
    const pickFiles = join(dataRoot, 'arquivos-escolhidos.txt');
    process.env.WARDEN_E2E_PICK_FILES = pickFiles;
    // Servidor local (L-09): a memória livre simulada vem deste arquivo, quando ele existe.
    const freeMemoryFile = join(dataRoot, 'memoria-livre.txt');
    process.env.WARDEN_E2E_FREE_MEMORY_FILE = freeMemoryFile;
    const java = testJava();
    process.env.WARDEN_E2E_HAS_JAVA = java ? '1' : '';
    // "Testar como o jogador recebe" (L-07): os jars do `cargo xtask installer`.
    process.env.WARDEN_E2E_HAS_INSTALLER = installerAvailable() ? '1' : '';
    // Os testes leem o registro de requisições do servidor de fixtures (`GET /__requests`).
    process.env.WARDEN_E2E_MOCK_URL = mockServer.url;
    const env = {
      ...process.env,
      WARDEN_DATA_ROOT: dataRoot,
      WARDEN_SECRET_BACKEND: `file:${join(dataRoot, 'cofre-de-teste')}`,
      WARDEN_E2E_MOCK_URL: mockServer.url,
      WARDEN_E2E_PICK_FOLDER: pickFolder,
      // Catálogo de versões (P1-05) pelas respostas gravadas no servidor de fixtures.
      WARDEN_API_BASE_MOJANG: mockServer.url,
      WARDEN_API_BASE_FABRIC: mockServer.url,
      WARDEN_API_BASE_FORGE: mockServer.url,
      WARDEN_API_BASE_NEOFORGE: mockServer.url,
      // Modrinth e CurseForge (P1-08): o inventário e os detalhes nunca vão à internet.
      WARDEN_API_BASE_MODRINTH: `${mockServer.url}/modrinth/v2/`,
      WARDEN_API_BASE_CURSEFORGE: `${mockServer.url}/curseforge/`,
      WARDEN_E2E_SAVE_FILE: saveFile,
      WARDEN_E2E_OPEN_URL: openUrlFile,
      WARDEN_E2E_CAPTURE_FILE: captureFile,
      WARDEN_E2E_PICK_FILES: pickFiles,
      // GitHub (V-03): API, servidor git e `raw.githubusercontent.com` simulados.
      WARDEN_API_BASE_GITHUB: `${mockServer.url}/github/api/`,
      // ✦ Diagnóstico com IA (D-04): o Gemini simulado de `mock-server/gemini.ts`.
      WARDEN_API_BASE_GEMINI: `${mockServer.url}/gemini/`,
      // A OpenAI e o Claude simulados (D-16 e D-17): `mock-server/openai.ts` e `anthropic.ts`.
      WARDEN_API_BASE_OPENAI: `${mockServer.url}/openai/`,
      WARDEN_API_BASE_ANTHROPIC: `${mockServer.url}/anthropic/`,
      // Conversa sem pack (D-19): o mclo.gs e o pastebin simulados de `mock-server/paste.ts`.
      WARDEN_API_BASE_MCLOGS: `${mockServer.url}/mclogs/1/raw/`,
      WARDEN_API_BASE_PASTEBIN: `${mockServer.url}/pastebin/raw/`,
      WARDEN_GIT_BASE_GITHUB: `${mockServer.url}/github/git/`,
      WARDEN_RAW_BASE_GITHUB: `${mockServer.url}/github/raw/`,
      // O link direto `https://…` vai para o mesmo caminho no servidor de fixtures (P1-11).
      WARDEN_E2E_DIRECT_VIA: `${mockServer.url}/direto/`,
      // "Testar como o jogador recebe" (L-07): os jars do instalador vêm do servidor de
      // fixtures e o Java do instalador não sai para a internet (proxy HTTPS fechado).
      WARDEN_INSTALLER_BASE: `${mockServer.url}/installer/`,
      WARDEN_PLAYER_INSTALL_JVM_ARGS: '-Dhttps.proxyHost=127.0.0.1 -Dhttps.proxyPort=9',
      WARDEN_E2E_FREE_MEMORY_FILE: freeMemoryFile,
      // Busca do culpado (D-12): cada rodada fica estável 0,5 s em vez de 20 s.
      WARDEN_E2E_BISECT_STABILITY_MS: '500',
      ...(java
        ? {
            WARDEN_E2E_FAKE_GAME: FAKE_GAME_DIR,
            WARDEN_E2E_JAVA: java.java,
            WARDEN_E2E_JAVA_MAJOR: java.major,
            WARDEN_E2E_FAKE_SERVER: FAKE_SERVER_DIR,
          }
        : {}),
    };
    tauriDriver = spawn(
      'tauri-driver',
      ['--port', String(DRIVER_PORT), '--native-driver', nativeDriver()],
      {
        env,
        stdio: ['ignore', 'inherit', 'inherit'],
      },
    );
    await waitForPort(DRIVER_PORT, 15_000);
  },

  afterTest: async (test, _context, { passed, duration }) => {
    if (!passed) {
      await reportFailure([test.parent, test.title].filter(Boolean).join(' › '), duration);
    }
  },

  onComplete: async (exitCode, _config, _capabilities, results: { finished: number }) => {
    tauriDriver?.kill();
    await mockServer?.close();
    if (dataRoot) {
      rmSync(dataRoot, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    }
    // Com `--shard` (CI do Linux), o WebdriverIO passa sem erro quando não acha nenhum arquivo.
    if (exitCode === 0 && results.finished === 0) {
      throw new Error('Nenhum arquivo de E2E rodou: confira `specs` e o `--shard`.');
    }
  },
};
