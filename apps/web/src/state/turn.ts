import type { Connection } from "../link/connection.ts";
import { computer } from "./link.ts";
import { say } from "./notice.ts";

/** What waits for its turn, with the names of the keys that it presses or needs. */
interface Turn {
  uses: readonly string[];
  /** Gives it up. Only for a key that is not sent yet. */
  drop?: (() => void) | undefined;
}

/** How long a key waits for a computer that does not answer: longer if it is far away. Later it could do harm. */
const patience = () => Math.min(Math.max(1_000, 2 * (computer()?.distance ?? 0)), 5_000);
/** More of it for each character that the computer is typing. */
const TYPING = 10;

/** Text and keys that are not sent yet, one after another. */
let queue: Promise<unknown> = Promise.resolve();
const waiting: Turn[] = [];

/** Text that was sent and may still be refused. It would then be written later, behind whatever has overtaken it. */
const underway = new Set<Promise<void>>();

/** Whether a key has to wait, or could be sent at once. */
export const isWaiting = (): boolean => waiting.length > 0;

/** Whether nothing came after it. */
export const isLast = (turn: Turn): boolean => waiting.at(-1) === turn;

export function enqueue(job: () => unknown, uses: readonly string[] = []): Turn {
  const turn = { uses };
  waiting.push(turn);
  queue = queue.then(caughtUp).then(job).catch(() => {}).then(() => leave(turn));
  return turn;
}

/** Until then the computer has time for its next answer. */
let due = 0;

/** The computer goes on, now with a text of this length. */
export function goesOn(length = 0): void {
  // The answer to something short must not take away the time of a long text behind it.
  due = Math.max(due, performance.now() + patience() + length * TYPING);
}

interface Key {
  uses?: readonly string[];
  /** What it needs besides its turn. */
  ready?: () => Promise<void>;
  /** Told at once when it is given up. */
  late?: () => void;
}

/**
 * A key that waits for its turn, but not long. If one is given up, so are all
 * others that wait: they were pressed for what it would have done.
 */
export function enqueueKey(job: (isLate: boolean) => unknown, { uses = [], ready, late }: Key = {}): void {
  let isLate = false;
  let end = performance.now() + patience();
  let timer = setTimeout(function look() {
    end = Math.max(end, due);
    const left = end - performance.now();
    if (left > 0) timer = setTimeout(look, left);
    else dropKeys();
  }, patience());
  const turn: Turn = enqueue(async () => {
    await ready?.();
    clearTimeout(timer);
    turn.drop = undefined;
    await job(isLate);
  }, uses);
  turn.drop = () => {
    clearTimeout(timer);
    isLate = true;
    // It will not be pressed, so letting go of it has nothing to wait for.
    turn.uses = [];
    turn.drop = undefined;
    late?.();
  };
}

function dropKeys(): void {
  for (const turn of waiting) turn.drop?.();
  say((text) => text.notArrived(""));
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

/** Letting go waits only for what needs the key. Text without an answer must not hold it down. */
export function outOfTurn(connection: Connection | null, name: string, send: (connection: Connection) => void): void {
  if (!connection) return;
  if (waiting.some(({ uses }) => uses.includes(name))) enqueue(() => connection.isOpen && send(connection));
  else send(connection);
}
