import type { Connection } from "../link/connection.ts";

/** Text, keys and clicks that are not sent yet, one after another. */
let queue: Promise<unknown> = Promise.resolve();
let waiting = 0;

export const isWaiting = (): boolean => waiting > 0;

export function enqueue(job: () => unknown): void {
  waiting++;
  queue = queue.then(job).catch(() => {}).then(() => void waiting--);
}

/**
 * Keys and clicks go out at once, unless there is text before them that has to be
 * written first. They belong to the connection of this moment: if it ends, so do they.
 */
export function inTurn(connection: Connection | null, send: (connection: Connection) => void): void {
  if (!connection) return;
  if (waiting === 0) send(connection);
  else enqueue(() => connection.isOpen && send(connection));
}
