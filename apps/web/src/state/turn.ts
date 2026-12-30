import type { Connection } from "../link/connection.ts";

/** What waits for its turn, with the names of the keys and buttons that it presses or needs. */
interface Turn {
  uses: readonly string[];
}

/** Text, keys and clicks that are not sent yet, one after another. */
let queue: Promise<unknown> = Promise.resolve();
const waiting: Turn[] = [];

/** Text that was sent and may still be refused. It would then be written later, behind whatever has overtaken it. */
const underway = new Set<Promise<void>>();

/** Whether a key or click has to wait, or could be sent at once. */
export const isWaiting = (): boolean => waiting.length > 0 || underway.size > 0;

/** Whether nothing came after it. */
export const isLast = (turn: Turn): boolean => waiting.at(-1) === turn;

export function enqueue(job: () => unknown, uses: readonly string[] = []): Turn {
  const turn = { uses };
  waiting.push(turn);
  queue = queue.then(caughtUp).then(job).catch(() => {}).then(() => leave(turn));
  return turn;
}

const leave = (turn: Turn): void => void waiting.splice(waiting.indexOf(turn), 1);

/** What was sent already and has to be done in another way, before all that waits. */
let again: Promise<unknown> = Promise.resolve();

export function enqueueFirst<T>(job: () => Promise<T>): Promise<T> {
  const turn = { uses: [] };
  waiting.unshift(turn);
  const done = again.then(job);
  again = done.catch(() => {}).then(() => leave(turn));
  return done;
}

/** Until nothing has to be done again. */
export async function caughtUp(): Promise<void> {
  for (let before; before !== again; ) await (before = again);
}

/** Remembers a text until the function that this returns is called. By then it is written, or `enqueueFirst` has it. */
export function sendsText(): () => void {
  let end = () => {};
  const answer = new Promise<void>((resolve) => (end = resolve));
  underway.add(answer);
  return () => {
    underway.delete(answer);
    end();
  };
}

/** Until the computer has answered every text. */
export async function answered(): Promise<void> {
  while (underway.size > 0) await Promise.all(underway);
}

/** Until all text before is where it belongs. */
export async function settled(): Promise<void> {
  await answered();
  await caughtUp();
}

/**
 * Keys and clicks go out at once, unless there is text before them that has to be
 * written first. They belong to the connection of this moment: if it ends, so do they.
 */
export function inTurn(connection: Connection | null, send: (connection: Connection) => void, uses: readonly string[] = []): void {
  if (!connection) return;
  if (!isWaiting()) send(connection);
  else {
    enqueue(async () => {
      await settled();
      if (connection.isOpen) send(connection);
    }, uses);
  }
}

/** Letting go waits only for what needs the key or button. Text without an answer must not hold it down. */
export function outOfTurn(connection: Connection | null, name: string, send: (connection: Connection) => void): void {
  if (!connection) return;
  if (waiting.some(({ uses }) => uses.includes(name))) enqueue(() => connection.isOpen && send(connection));
  else send(connection);
}
