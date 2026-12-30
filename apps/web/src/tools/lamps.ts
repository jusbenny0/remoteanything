import type { Light, Request } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { say, sayWhy } from "../state/notice.ts";
import { Value } from "../state/value.ts";

/** What a light should do; at least one of them. */
export type Change = Partial<Pick<Light, "on" | "level" | "temperature" | "color">>;

/** The lights as far as they are known, with changes that are on their way. */
export const lights = new Value<readonly Light[] | null>(null);

type LightsSet = Extract<Request, { type: "lights.set" }>;

/** Time between two changes of one light, which has a small computer of its own. */
const PACE = 120;
const waiting = new Map<string, Change>();
const running = new Map<string, Promise<boolean>>();
let changes = 0;

export async function refresh(): Promise<void> {
  const before = changes;
  const known = await computer()?.ask({ type: "lights.list" }, "lights");
  // An answer from before a change would take it back for a moment.
  if (known && before === changes && !running.size) lights.set(known);
}

/** What two changes in a row do together. */
export function merged(first: Change | undefined, then: Change): Change {
  if (then.on === false) return { on: false };
  const { on, ...both } = { ...first, ...then };
  if (then.temperature != null) delete both.color;
  if (then.color != null) delete both.temperature;
  return then.on ? { ...both, on: true } : on ? { ...both, on } : both;
}

function after(light: Light, change: Change): Light {
  const next: Light = { ...light, on: change.on ?? true };
  if (change.level != null) next.level = change.level;
  if (change.temperature != null) Object.assign(next, { temperature: change.temperature, color: null });
  if (change.color != null) Object.assign(next, { color: change.color, temperature: null });
  return next;
}

function show(id: string, next: (light: Light) => Light): void {
  changes++;
  const known = lights.get();
  if (known) lights.set(known.map((light) => (light.id === id ? next(light) : light)));
}

/**
 * Shows a change at once and sends it. While one is on its way the newer ones
 * wait and become one. Tells whether the light did it.
 */
export function change(id: string, wanted: Change): Promise<boolean> {
  show(id, (light) => after(light, wanted));
  waiting.set(id, merged(waiting.get(id), wanted));
  const now = running.get(id) ?? send(id).finally(() => running.delete(id));
  running.set(id, now);
  return now;
}

async function send(id: string): Promise<boolean> {
  let done = false;
  for (let next = waiting.get(id); next; next = waiting.get(id)) {
    waiting.delete(id);
    try {
      const light = await computer()?.ask({ type: "lights.set", light: id, ...next } as LightsSet, "light");
      done = !!light?.available;
      if (!light) say((text) => text.notConnected);
      else if (!done) say((text) => `${light.name}: ${text.lightAway}`);
      if (light && (!waiting.has(id) || !done)) show(id, () => light);
      // More of the same would not reach it either.
      if (!done) waiting.delete(id);
    } catch (error) {
      done = false;
      waiting.delete(id);
      sayWhy(error);
    }
    await new Promise((resolve) => setTimeout(resolve, PACE));
  }
  if (!done) setTimeout(() => void refresh().catch(() => {}));
  return done;
}
