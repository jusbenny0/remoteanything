import type { Connection } from "../link/connection.ts";
import type { Request } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import type { Touch } from "../state/letgo.ts";
import { whileHeld } from "../state/letgo.ts";
import { computer } from "../state/link.ts";
import { caughtUp, enqueue, enqueueKey, goesOn, isLast, isWaiting, outOfTurn } from "../state/turn.ts";
import { say } from "../state/notice.ts";
import { Value } from "../state/value.ts";
import { tick } from "../ui/feel.ts";
import type { Key, Modifier } from "./keys.ts";
import { isModifier, keyOf } from "./keys.ts";
import { isPasted, mustWait, type } from "./paste.ts";
import type { Step } from "./typist.ts";
import type { Outcome } from "./writer.ts";
import { LONGEST } from "./writer.ts";

/** Modifiers that wait for the next key after a tap. */
export const latched = new Value<ReadonlySet<Modifier>>(new Set());

/** Modifiers under a finger right now, and the connection on which another key used them, or `late` if that was given up. */
const held = new Map<Modifier, Connection | "late" | null>();

/** What the computer could not type, until the next try. */
export const unwritable = new Value(false);

const FIRST_REPEAT = 420;
const REPEAT = 45;
const REPEATING = new Set(["backspace", "delete", "left", "right", "up", "down", "pageup", "pagedown", "space"]);
/** Beyond this the computer has to catch up first; it queues 256. */
const BATCH = 60;

/** What the computer has not confirmed yet, with the places that it takes there. The oldest is first. */
const flying = new Map<Promise<unknown>, number>();

/** Only for what the computer answers by itself. Something that has to wait for its turn here would never get it. */
function fly<T>(answer: Promise<T>, places = 1): Promise<T> {
  const land = () => {
    flying.delete(settled);
    goesOn();
  };
  const settled: Promise<void> = answer.then(land, land);
  flying.set(settled, places);
  return answer;
}

/** Waits until the computer has caught up, also with what it refused at first. */
async function room(): Promise<void> {
  const taken = () => [...flying.values()].reduce((sum, places) => sum + places, 0);
  while (taken() >= BATCH) await flying.keys().next().value;
  await caughtUp();
}

const unlatch = () => latched.set(new Set());
// A modifier must not wait for a key that is pressed after a break.
whileHeld(unlatch);

const nameOf = (key: string) => `key ${key}`;

/** After the text before it, and not at all if that fails. */
function afterText(connection: Connection, send: () => void, uses: string[] = []): void {
  const isStopped = stopping();
  if (!isWaiting()) return send();
  const press = (isLate: boolean) => {
    // Text behind it would end up in the wrong place.
    if (isLate) failures++;
    else if (connection.isOpen && !isStopped()) send();
  };
  enqueueKey(press, { uses: [...uses, ...[...held.keys()].map(nameOf)] });
}

/** Sends a key if the computer is there, else says that it is not. */
function tell(request: Request): void {
  const connection = computer();
  if (connection) afterText(connection, () => connection.tell(request));
  else say((text) => text.notConnected);
}

const keyUp = (connection: Connection | null, key: string) => outOfTurn(connection, nameOf(key), (computer) => computer.keyUp(key));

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
  afterText(connection, () => connection.keyDown(key.key), [nameOf(key.key)]);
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
      const used = held.get(name);
      if (used && used !== "late") keyUp(used, name);
      held.delete(name);
    },
  };
}

function useHeld(): void {
  for (const [name, used] of held) {
    if (used && used !== "late") continue;
    const connection = computer();
    if (!connection) continue;
    held.set(name, connection);
    const late = () => held.has(name) && held.set(name, "late");
    const press = () => connection.keyDown(name);
    if (isWaiting()) enqueueKey((isLate) => !isLate && connection.isOpen && press(), { uses: [nameOf(name)], late });
    else press();
  }
}

function repeat(key: string): Touch {
  press(key);
  let timer = setTimeout(function again() {
    // What piles up would go on after the finger has left.
    if (!isWaiting()) press(key);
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
  void Promise.all(steps.map((step) => write(step, true))).then((outcomes) => {
    if (outcomes.includes("unsent")) say((text) => text.notConnected);
    else if (outcomes.includes("lost")) say((text) => text.maybeNotArrived(""));
  });
}

/**
 * Performs the step after those before it and tells what became of it.
 * It belongs to the connection of this moment: it never turns up later.
 */
export function write(step: Step, isDrawn = false): Promise<Outcome> {
  unwritable.set(false);
  const connection = computer();
  if (!connection) return Promise.resolve("unsent");
  return "type" in step ? writeText(connection, step.type, isDrawn) : writeKey(connection, step.key, step.times, isDrawn);
}

/** Text that waits for its turn. What is typed meanwhile goes with it, so that not every letter waits for an answer. */
interface Growing {
  connection: Connection;
  text: string;
  isDrawn: boolean;
  isLast: () => boolean;
  outcome: Promise<Outcome>;
}

let growing: Growing | null = null;

function writeText(connection: Connection, text: string, isDrawn: boolean): Promise<Outcome> {
  if (
    growing?.isLast() &&
    growing.connection === connection &&
    growing.isDrawn === isDrawn &&
    growing.text.length + text.length <= LONGEST &&
    isPasted(growing.text) === isPasted(text)
  ) {
    growing.text += text;
    return growing.outcome;
  }
  const mine: Growing = { connection, text, isDrawn, isLast: () => false, outcome: Promise.resolve("done") };
  mine.outcome = new Promise((resolve) => {
    const isStopped = stopping(isDrawn);
    const turn = enqueue(async () => {
      // What is typed meanwhile still goes with it.
      await room();
      if (growing === mine) growing = null;
      if (isStopped()) return resolve("refused");
      const waits = mine.text.length > BATCH || mustWait(mine.text);
      const outcome = answered(type(connection, mine.text, fly), isDrawn);
      resolve(outcome);
      if (waits) await outcome;
    });
    mine.isLast = () => isLast(turn);
  });
  growing = mine;
  return mine.outcome;
}

function writeKey(connection: Connection, key: string, times: number, isDrawn: boolean): Promise<Outcome> {
  return new Promise((resolve) => {
    const isStopped = stopping(isDrawn);
    const send = async (isLate: boolean) => {
      if (isLate && !isDrawn) failures++;
      if (isLate) return resolve("refused");
      if (isStopped()) return resolve("refused");
      const click = { type: "key.event", key, action: "click" } as const;
      const outcomes: Promise<Outcome>[] = [];
      for (let i = 1; i <= times; i++) {
        if (i < times && i % BATCH !== 0) {
          connection.tell(click);
          continue;
        }
        const outcome = fly(answered(connection.do(click), isDrawn), i % BATCH || BATCH);
        outcomes.push(outcome);
        if (i % BATCH === 0) await outcome;
      }
      // Not waited for: the next letter must not wait until this one is written.
      resolve(Promise.all(outcomes).then((all) => all.find((outcome) => outcome !== "done") ?? "done"));
    };
    enqueueKey(send, { ready: room });
  });
}

/** How often text of the field did not get through. */
let failures = 0;

/**
 * Whether text before this failed since now. What was typed behind it would end
 * up in front of it, so it comes back to the field too. Drawn keys have no field.
 */
function stopping(isDrawn = false): () => boolean {
  const before = failures;
  return () => !isDrawn && failures !== before;
}

function answered(answer: Promise<void>, isDrawn: boolean): Promise<Outcome> {
  return answer.then(
    () => "done",
    (error: unknown) => {
      if (!isDrawn) failures++;
      if (!(error instanceof Refused)) return "lost";
      if (error.code === "unsupported_text") unwritable.set(true);
      else say((text) => text.errors[error.code] ?? text.failed);
      return "refused";
    },
  );
}
