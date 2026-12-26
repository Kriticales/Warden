/**
 * O log do app nos E2E: os arquivos da rodada e a conferência da regra "a rede nunca segura a
 * trava do pack" (ADR-0078). No build de debug, o detector (`warden_core::lock_watch`) escreve
 * no log quem espera com a trava na mão; aqui isso reprova a rodada inteira.
 */
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

/** O código da violação no log (`warden_core::lock_watch::LOCK_HELD_WHILE_WAITING`). */
const VIOLATION = 'LOCK_HELD_WHILE_WAITING';

/**
 * Os logs do app (`logs/warden.AAAA-MM-DD.log`) dentro da pasta de dados do E2E, do mais novo
 * ao mais velho. Uma rodada que passa da meia-noite deixa mais de um.
 */
export function appLogs(root: string): string[] {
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
  return found.map(({ path }) => path);
}

/** As linhas do log em que o detector acusou uma espera com a trava do pack na mão. */
export function lockViolations(log: string): string[] {
  return log.split('\n').filter((line) => line.includes(VIOLATION));
}

/**
 * Lança um erro com as violações de todos os logs da rodada. Sem log nenhum também lança: a
 * conferência que não leu nada passaria por engano.
 */
export function assertNoLockViolations(root: string): void {
  const logs = appLogs(root);
  if (logs.length === 0) {
    throw new Error(`Regra da trava (ADR-0078): nenhum log do app em ${root} para conferir.`);
  }
  const violations = logs.flatMap((path) => lockViolations(readFileSync(path, 'utf8')));
  if (violations.length > 0) {
    throw new Error(
      `O app esperou com a trava do pack na mão durante os E2E (ADR-0078):\n${violations.join('\n')}`,
    );
  }
}
