/**
 * Backend simulado para os testes de componente: `mockIPC` com eventos ligados, respostas por
 * comando e o registro das chamadas. Comando sem resposta definida falha o teste (devolve um
 * `app.INTERNAL` dizendo qual faltou), para nada passar por acaso.
 */
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';

import type { AppError } from '../lib/ipc/bindings';
import { makeAppError, makeAppInfo } from './factories';

/** Resposta de um comando: valor, função dos argumentos ou promessa. Lançar = erro do IPC. */
export type Handler = (args: Record<string, unknown>) => unknown;

export interface IpcCall {
  command: string;
  args: Record<string, unknown>;
}

export interface MockBackend {
  calls: IpcCall[];
  /** Chamadas de um comando. */
  callsOf: (command: string) => IpcCall[];
  /** Emite um evento global como o Rust faria (`operation-updated`, `pack-changed`). */
  emit: (event: string, payload: unknown) => Promise<void>;
}

/** Erro do IPC: o Tauri rejeita com o `AppError` serializado. */
export function ipcError(error: AppError): never {
  // É o que o IPC do Tauri faz: rejeita com o objeto serializado, não com um `Error`.
  // eslint-disable-next-line @typescript-eslint/only-throw-error
  throw error;
}

/** Resposta que só chega quando o teste manda (para ver o estado de carregamento antes). */
export interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  /** Rejeita como o IPC: com o `AppError` serializado. */
  fail: (error: AppError) => void;
}

export function deferred<T>(): Deferred<T> {
  let resolve: (value: T) => void = () => undefined;
  let fail: (error: AppError) => void = () => undefined;
  const promise = new Promise<T>((done, reject) => {
    resolve = done;
    fail = (error) => {
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- igual ao IPC
      reject(error);
    };
  });
  return { promise, resolve, fail };
}

const DEFAULTS: Record<string, Handler> = {
  app_info: () => makeAppInfo(),
  operations_list: () => [],
  // Atualizações (P1-12): sem relatório e sem verificação automática.
  updates_report: () => null,
  updates_check: () => null,
  // Manutenção dos mods (W-04): nada a dizer.
  maintenance_check: () => ({
    items: [],
    local: 0,
    latestRelease: null,
    modrinth: null,
    curseforge: null,
  }),
  // A tela inicial é Meus packs (P1-07): sem packs, a lista vem vazia.
  packs_list: () => [],
  // O arquivo da lista foi lido por inteiro ao abrir o app.
  packs_list_recovery: () => null,
  // Testar (L-04): nenhum jogo aberto e nenhum teste gravado.
  test_game_state: () => null,
  test_sessions_list: () => [],
  test_live_console: () => [],
  // Servidor local (L-09): nenhum aberto.
  server_current: () => null,
  // Diagnóstico (D-03): o pack nunca foi verificado.
  diagnostics_report_get: () => null,
  // Saúde do pack (D-08): nenhuma nota calculada.
  health_get: () => null,
  health_list: () => [],
  // Travamentos (D-06): nenhum teste travou.
  crashes_list: () => ({
    groups: [],
    retention: { budgetBytes: 500 * 1024 * 1024, nearLimit: false, overLimit: false, prunable: [] },
  }),
  // Desempenho do último teste (bug-01): nenhum teste carregou.
  perf_last_test: () => null,
  // Conversas do Sculk (D-04): nenhuma (os Travamentos procuram a conversa ligada).
  ai_conversations_list: () => [],
  // Busca do culpado (D-12): nenhuma guardada.
  bisect_get: () => null,
  // Downloads manuais da CurseForge (L-06): nenhum esperando.
  cf_blocked_list: () => [],
  // O que mudou durante o teste (C-03): nenhuma captura.
  capture_get: () => null,
  // Vigia de mudanças externas do pack aberto (A-05).
  pack_watch_start: () => null,
  pack_watch_stop: () => null,
  // Editor de scripts (C-07): pack sem KubeJS nem CraftTweaker.
  scripts_info: () => ({
    env: { kubejs: null, crafttweaker: null },
    kubejsSnippets: [],
    crafttweakerSnippets: [],
    instanceReady: false,
  }),
  // Importar modpack (P1-19): o pack não foi importado, nada para revisar em Problemas.
  import_review: () => null,
  // Sensor Sculk (D-04; ADR-0064): o provedor das conversas novas e os modelos da chave.
  ai_settings_get: () => ({
    provider: 'gemini',
    keyConfigured: false,
    models: null,
    providers: [],
    order: ['gemini', 'openai', 'anthropic'],
  }),
  // Chaves e contas (ADR-0069): nenhuma chave no cofre e nada vindo do `.env` antigo (o aviso
  // da migração é lido ao abrir o app).
  secrets_overview: () => ({
    keys: ['curseforge', 'gemini', 'openai', 'anthropic', 'github'].map((kind) => ({
      kind,
      configured: false,
      hint: null,
      check: null,
    })),
    migration: null,
  }),
  ai_models_get: () => ({ economical: 'gemini-9.1-flash-lite', careful: 'gemini-9.1-flash' }),
  // Registros do frontend (`tauri-plugin-log`) e links externos (`opener`).
  'plugin:log|log': () => null,
  'plugin:opener|open_url': () => null,
};

/** Liga o backend simulado. `handlers` substitui ou acrescenta comandos aos padrões. */
export function mockBackend(handlers: Record<string, Handler> = {}): MockBackend {
  const calls: IpcCall[] = [];
  const all = { ...DEFAULTS, ...handlers };
  mockIPC(
    (command, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      calls.push({ command, args });
      const handler = all[command];
      if (!handler) {
        // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- igual ao IPC
        return Promise.reject(
          makeAppError(
            { domain: 'app', code: 'INTERNAL' },
            { detail: `comando sem resposta no teste: ${command}` },
          ),
        );
      }
      return handler(args);
    },
    { shouldMockEvents: true },
  );
  return {
    calls,
    callsOf: (command) => calls.filter((call) => call.command === command),
    emit: (event, payload) => emit(event, payload),
  };
}
