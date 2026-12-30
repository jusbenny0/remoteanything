import type { Connection } from "../link/connection.ts";
import type { Request } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import type { Touch } from "../state/letgo.ts";
import { whileHeld } from "../state/letgo.ts";
import { computer } from "../state/link.ts";
import { say } from "../state/notice.ts";
import { Value } from "../state/value.ts";
import { tick } from "../ui/feel.ts";
import type { Key, Modifier } from "./keys.ts";
import { isModifier, keyOf } from "./keys.ts";
import { mustWait, type } from "./paste.ts";
import type { Step } from "./typist.ts";
import type { Outcome } from "./writer.ts";

/** Modifiers that wait for the next key after a tap. */
export const latched = new Value<ReadonlySet<Modifier>>(new Set());

/** Modifiers under a finger right now, and the connection on which another key used them. */
const held = new Map<Modifier, Connection | null>();

/** What the computer could not type, until the next try. */
export const unwritable = new Value(false);

const FIRST_REPEAT = 420;
const REPEAT = 45;
const REPEATING = new Set(["backspace", "delete", "left", "right", "up", "down", "pageup", "pagedown", "space"]);
/** Beyond this the computer has to catch up first; it queues 256. */
const BATCH = 60;

const unlatch = () => latched.set(new Set());
// A modifier must not wait for a key that is pressed after a break.
whileHeld(unlatch);

/** Text and keys that are not sent yet, one after another. */
let queue: Promise<unknown> = Promise.resolve();
let waiting = 0;

function enqueue(job: () => unknown): void {
  waiting++;
  queue = queue.then(job).catch(() => {}).then(() => void waiting--);
}

/**
 * Keys go out at once, unless there is text before them that has to be written
 * first. They belong to the connection of this moment: if it ends, so do they.
 */
function inTurn(connection: Connection | null, send: (connection: Connection) => void): void {
  if (!connection) return;
  if (waiting === 0) send(connection);
  else enqueue(() => connection.isOpen && send(connection));
}

/** Sends a key if the computer is there, else says that it is not. */
function tell(request: Request): void {
  const connection = computer();
  if (connection) inTurn(connection, () => connection.tell(request));
  else say((text) => text.notConnected);
}

const keyDown = (connection: Connection | null, key: string) => inTurn(connection, (computer) => computer.keyDown(key));
const keyUp = (connection: Connection | null, key: string) => inTurn(connection, (computer) => computer.keyUp(key));

/** A finger on a drawn key. */
export function touchKey(key: Key): Touch {
  tick();
  if (isModifier(key.key)) return touchModifier(key.key);
  useHeld();
  const modifiers = latched.get();
  const shift = modifiers.has("shift") || held.has("shift");
  const others = [...modifiers, ...held.keys()].some((name) => name !== "shift");
  if (key.shifted && !others) {
    typeDrawn([{ type: shift ? key.shifted : key.key }]);
    unlatch();
    return {};
  }
  if (modifiers.size > 0) {
    combine(key.key);
    return {};
  }
  if (REPEATING.has(key.key)) return repeat(key.key);
  const connection = computer();
  if (!connection) {
    press(key.key);
    return {};
  }
  keyDown(connection, key.key);
  return { end: () => keyUp(connection, key.key) };
}

/** Tapped, a modifier waits for the next key. Held, it is held on the computer too. */
function touchModifier(name: Modifier): Touch {
  held.set(name, null);
  return {
    lift() {
      if (held.get(name)) return;
      // By itself this key opens the menu of the desktop, so a tap has to do that.
      if (name === "meta") return press("meta");
      const next = new Set(latched.get());
      if (!next.delete(name)) next.add(name);
      latched.set(next);
    },
    end() {
      keyUp(held.get(name) ?? null, name);
      held.delete(name);
    },
  };
}

function useHeld(): void {
  for (const [name, used] of held) {
    if (used) continue;
    const connection = computer();
    keyDown(connection, name);
    held.set(name, connection);
  }
}

function repeat(key: string): Touch {
  press(key);
  let timer = setTimeout(function again() {
    // What piles up would go on after the finger has left.
    if (waiting === 0) press(key);
    timer = setTimeout(again, REPEAT);
  }, FIRST_REPEAT);
  return { end: () => clearTimeout(timer) };
}

export const press = (key: string): void => tell({ type: "key.event", key, action: "click" });

export function combine(key: string): void {
  tell({ type: "key.combo", keys: [...latched.get(), key].join("+") });
  unlatch();
}

/** Keys of a real keyboard pressed together. */
export const combination = (keys: string): void => tell({ type: "key.combo", keys });

/** Whether the next character is a shortcut instead of text. */
export const isShortcut = (): boolean => latched.get().size > 0 || held.size > 0;

/** Characters from the keyboard of the phone while a modifier is on. */
export function shortcut(steps: Step[]): void {
  useHeld();
  for (const step of steps) {
    const keys = "type" in step ? [...step.type].map(keyOf) : [step.key];
    for (const key of keys) {
      if (!key) continue;
      if (latched.get().size > 0) combine(key);
      else press(key);
    }
  }
}

/** From drawn keys, where no field shows what was typed. */
export function typeDrawn(steps: Step[]): void {
  void write(steps).then((outcome) => {
    if (outcome === "unsent") say((text) => text.notConnected);
    if (outcome === "lost") say((text) => text.maybeNotArrived(""));
  });
}

/**
 * Performs the steps after those before them and tells what became of them.
 * They belong to the connection of this moment: they never turn up later.
 */
export function write(steps: Step[]): Promise<Outcome> {
  unwritable.set(false);
  const connection = computer();
  if (!connection) return Promise.resolve("unsent");
  return new Promise((resolve) => {
    enqueue(async () => {
      const answers = await sendAll(connection, steps);
      // Not waited for: the next letter must not wait until this one is written.
      void Promise.all(answers).then((failures) => resolve(whatHappened(failures.filter((failure) => failure !== null))));
    });
  });
}

/** Why a part did not get there, and what it would have written. */
interface Failure {
  error: unknown;
  text: string;
}

function whatHappened(failures: Failure[]): Outcome {
  if (failures.length === 0) return "done";
  for (const { error } of failures) {
    if (!(error instanceof Refused)) return "lost";
    if (error.code === "unsupported_text") unwritable.set(true);
    else say((text) => text.errors[error.code] ?? text.failed);
  }
  return { refused: failures.map(({ text }) => text).join("") };
}

/** Every step has an answer, or stands before one that has. */
async function sendAll(connection: Connection, steps: Step[]): Promise<Promise<Failure | null>[]> {
  const answers: Promise<Failure | null>[] = [];
  const keep = (answer: Promise<void>, text: string) => {
    const kept = answer.then(() => null, (error: unknown) => ({ error, text }));
    answers.push(kept);
    return kept;
  };
  for (const step of steps) {
    if ("type" in step) {
      const characters = [...step.type];
      for (let from = 0; from < characters.length; from += BATCH * 5) {
        const text = characters.slice(from, from + BATCH * 5).join("");
        const wait = characters.length > BATCH || mustWait(connection, text);
        const answered = keep(type(connection, text), text);
        if (wait) await answered;
      }
    } else {
      for (let i = 1; i <= step.times; i++) {
        const click = { type: "key.event", key: step.key, action: "click" } as const;
        const ask = () => keep(connection.do(click), step.key === "enter" ? "\n" : "");
        if (i % BATCH === 0) await ask();
        else if (i === step.times) void ask();
        else connection.tell(click);
      }
    }
  }
  return answers;
}
