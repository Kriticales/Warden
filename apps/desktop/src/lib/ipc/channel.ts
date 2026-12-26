/**
 * Canal de uma operação longa (`Channel<OperationEvent>`; ARCHITECTURE §4.3): o comando recebe
 * o canal e manda por ele etapas, progresso, avisos e linhas de console enquanto roda.
 */
import { Channel } from '@tauri-apps/api/core';

import { commands, type OperationEvent, type OperationId } from './bindings';

/** Um canal que entrega cada evento, na ordem, a `onEvent`. */
export function operationChannel(
  onEvent: (event: OperationEvent) => void,
): Channel<OperationEvent> {
  const channel = new Channel<OperationEvent>();
  channel.onmessage = onEvent;
  return channel;
}

/**
 * Roda um comando que manda o ID da operação pelo canal (`started`) e o cancela no backend
 * quando `signal` aborta, antes ou depois de o ID chegar.
 */
export async function cancellable<T>(
  signal: AbortSignal,
  run: (channel: Channel<OperationEvent>) => Promise<T>,
): Promise<T> {
  let operation: OperationId | null = null;
  const cancel = () => {
    if (operation !== null) void commands.operationCancel(operation);
  };
  const channel = operationChannel((event) => {
    if (event.type !== 'started') return;
    operation = event.operationId;
    if (signal.aborted) cancel();
  });
  signal.addEventListener('abort', cancel, { once: true });
  try {
    return await run(channel);
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}
