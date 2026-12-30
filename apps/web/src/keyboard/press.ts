import { Refused } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { whileHeld } from "../state/letgo.ts";
import { Value } from "../state/value.ts";
import { tick } from "../ui/feel.ts";
import type { Key, Modifier } from "./keys.ts";
import { isModifier, keyOf } from "./keys.ts";
import type { Step } from "./typist.ts";

/** Modifiers that wait for the next key after a tap. */
export const latched = new Value<ReadonlySet<Modifier>>(new Set());

/** Modifiers under a finger right now, and whether another key used them. */
const held = new Map<Modifier, boolean>();

/** What the computer could not type, until the next try. */
export const unwritable = new Value(false);

const FIRST_REPEAT = 420;
const REPEAT = 45;
const REPEATING = new Set(["backspace", "delete", "left", "right", "up", "down", "pageup", "pagedown", "space"]);
/** Beyond this the computer has to catch up first; it queues 256. */
const BATCH = 60;

/** A finger on a drawn key. Returns what to do when it leaves. */
export function touchKey(key: Key): () => void {
  tick();
  if (isModifier(key.key)) return touchModifier(key.key);
  useHeld();
  const waiting = latched.get();
  const shift = waiting.has("shift") || held.has("shift");
  const others = [...waiting, ...held.keys()].some((name) => name !== "shift");
  if (key.shifted && !others) {
    type(shift ? key.shifted : key.key);
    unlatch();
    return () => {};
  }
  if (waiting.size > 0) {
    combine(key.key);
    return () => {};
  }
  if (REPEATING.has(key.key)) return repeat(key.key);
  computer()?.keyDown(key.key);
  return () => computer()?.keyUp(key.key);
}

/** Tapped, a modifier waits for the next key. Held, it is held on the computer too. */
function touchModifier(name: Modifier): () => void {
  held.set(name, false);
  return () => {
    const used = held.get(name);
    held.delete(name);
    if (used) return computer()?.keyUp(name);
    // By itself this key opens the menu of the desktop, so a tap has to do that.
    if (name === "meta") return press("meta");
    const next = new Set(latched.get());
    if (!next.delete(name)) next.add(name);
    latched.set(next);
  };
}

function useHeld(): void {
  for (const [name, used] of held) {
    if (!used) computer()?.keyDown(name);
    held.set(name, true);
  }
}

function repeat(key: string): () => void {
  press(key);
  let timer = setTimeout(function again() {
    press(key);
    timer = setTimeout(again, REPEAT);
  }, FIRST_REPEAT);
  const stop = () => clearTimeout(timer);
  const ended = whileHeld(stop);
  return () => {
    stop();
    ended();
  };
}

export function press(key: string): void {
  computer()?.tell({ type: "key.event", key, action: "click" });
}

export function combine(key: string): void {
  computer()?.tell({ type: "key.combo", keys: [...latched.get(), key].join("+") });
  unlatch();
}

const unlatch = () => latched.set(new Set());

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

function type(text: string): void {
  write([{ type: text }]);
}

let writing: Promise<unknown> = Promise.resolve();

/** Performs the steps in order. */
export function write(steps: Step[]): void {
  writing = writing.then(() => writeNow(steps)).catch(() => {});
}

async function writeNow(steps: Step[]): Promise<void> {
  unwritable.set(false);
  const answers: Promise<void>[] = [];
  const connection = computer();
  for (const step of steps) {
    // The rest must not turn up on the computer minutes later.
    if (!connection?.isOpen) return;
    if ("type" in step) {
      const characters = [...step.type];
      for (let from = 0; from < characters.length; from += BATCH * 5) {
        const text = characters.slice(from, from + BATCH * 5).join("");
        const answer = connection.do({ type: "text.type", text });
        answers.push(answer);
        if (characters.length > BATCH) await answer.catch(() => {});
      }
    } else {
      for (let i = 1; i <= step.times; i++) {
        const click = { type: "key.event", key: step.key, action: "click" } as const;
        if (i % BATCH === 0) await connection.do(click).catch(() => {});
        else connection.tell(click);
      }
    }
  }
  // Not waited for: the next letter must not wait until this one is written.
  void Promise.all(answers).catch((error) => {
    if (error instanceof Refused && error.code === "unsupported_text") unwritable.set(true);
  });
}
