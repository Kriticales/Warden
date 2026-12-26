// @vitest-environment node
// A conferência da regra da trava no fim dos E2E (`lock-log.ts`, ADR-0078): se ela não achar a
// linha do detector, a rodada passa com o defeito.
import { mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { appLogs, assertNoLockViolations, lockViolations } from './lock-log';

const START = '2026-12-26T01:00:00.000000Z  INFO warden_app: Warden aberto version="1.1.2"';
// O formato do `tracing-subscriber` para o `tracing::error!` do detector.
const NETWORK =
  '2026-12-26T01:00:05.123456Z ERROR warden_core::lock_watch: espera com a trava do pack na mão ' +
  'code="LOCK_HELD_WHILE_WAITING" pack=01K7Q000000000000000000000 access=Read ' +
  'taken_at=src/commands/updates.rs:136:17 wait=Network what=127.0.0.1';
const REENTRY = NETWORK.replace('wait=Network', 'wait=Reentry');

let root: string;

function writeLog(day: string, lines: string[]): string {
  const dir = join(root, 'logs');
  mkdirSync(dir, { recursive: true });
  const path = join(dir, `warden.${day}.log`);
  writeFileSync(path, `${lines.join('\n')}\n`);
  return path;
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'warden-lock-log-'));
});

afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

describe('lockViolations', () => {
  it('acha a rede e a trava pedida duas vezes, e só elas', () => {
    expect(lockViolations([START, NETWORK, '', REENTRY].join('\n'))).toEqual([NETWORK, REENTRY]);
    expect(lockViolations(`${START}\n`)).toEqual([]);
    expect(lockViolations('')).toEqual([]);
  });

  it('usa o código que o detector escreve', () => {
    const detector = resolve(import.meta.dirname, '../../../crates/warden-core/src/lock_watch.rs');
    const code = /LOCK_HELD_WHILE_WAITING: &str = "([^"]+)"/.exec(readFileSync(detector, 'utf8'));
    expect(lockViolations(`code="${String(code?.[1])}"`)).toHaveLength(1);
  });
});

describe('assertNoLockViolations', () => {
  it('reprova com a linha da violação, também num log que não é o mais novo', () => {
    utimesSync(writeLog('2026-12-25', [START, NETWORK]), 1000, 1000);
    writeLog('2026-12-26', [START]);
    expect(() => {
      assertNoLockViolations(root);
    }).toThrow(/ADR-0078[\s\S]*updates\.rs:136:17 wait=Network/);
  });

  it('passa com o log limpo', () => {
    writeLog('2026-12-26', [START]);
    expect(() => {
      assertNoLockViolations(root);
    }).not.toThrow();
  });

  it('reprova quando não há log para conferir', () => {
    expect(() => {
      assertNoLockViolations(root);
    }).toThrow(/nenhum log do app/);
  });
});

describe('appLogs', () => {
  it('lista os logs do mais novo ao mais velho, sem os das instâncias', () => {
    const old = writeLog('2026-12-25', [START]);
    utimesSync(old, 1000, 1000);
    const recent = writeLog('2026-12-26', [START]);
    const instance = join(root, 'instances', 'logs');
    mkdirSync(instance, { recursive: true });
    writeFileSync(join(instance, 'warden.2026-12-26.log'), NETWORK);
    expect(appLogs(root)).toEqual([recent, old]);
  });
});
