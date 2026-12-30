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
/** Lights as they were before changes that nobody has confirmed. */
const before = new Map<string, Light>();
let changes = 0;
let fingers = 0;
let isMissed = false;

/** Some tell nothing about how they shine while they are off, but they come back the same. */
export function kept(light: Light, known: Light | undefined): Light {
  if (!known || (light.on && light.available)) return light;
  const isTold = light.color != null || light.temperature != null;
  return {
    ...light,
    level: light.level ?? known.level,
    ...(isTold ? {} : { color: known.color, temperature: known.temperature }),
  };
}

export async function refresh(): Promise<void> {
  const from = changes;
  const known = await computer()?.ask({ type: "lights.list" }, "lights");
  if (!known) return;
  // Nobody wants a light to move away under the finger.
  if (fingers) isMissed = true;
  // An answer from before a change would take it back for a moment.
  else if (from === changes && !running.size) lights.set(known.map((light) => kept(light, lights.get()?.find(({ id }) => id === light.id))));
}

/** While a finger is down, only the finger changes what is shown. */
export function hold(): void {
  fingers++;
  const end = () => {
    removeEventListener("pointerup", end);
    removeEventListener("pointercancel", end);
    fingers = Math.max(0, fingers - 1);
    if (fingers || !isMissed) return;
    isMissed = false;
    void refresh().catch(() => {});
  };
  addEventListener("pointerup", end);
  addEventListener("pointercancel", end);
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
  const light = lights.get()?.find((light) => light.id === id);
  if (light && !before.has(id)) before.set(id, light);
  show(id, (light) => after(light, wanted));
  waiting.set(id, merged(waiting.get(id), wanted));
  const now = running.get(id) ?? send(id).finally(() => running.delete(id));
  running.set(id, now);
  return now;
}

/** What several lights look like together. */
export function together(all: readonly Light[], name: string): Light {
  const there = all.filter(({ available }) => available);
  const lit = there.filter(({ on }) => on);
  const shown = lit.length ? lit : there;
  const levels = shown.flatMap(({ level }) => level ?? []);
  const { color, temperature } = shown.find(({ color, temperature }) => color ?? temperature != null) ?? {};
  return {
    id: "",
    name,
    available: there.length > 0,
    on: lit.length > 0,
    level: levels.length ? levels.reduce((sum, level) => sum + level, 0) / levels.length : undefined,
    color,
    temperature,
    has_level: there.some(({ has_level }) => has_level),
    has_temperature: there.some(({ has_temperature }) => has_temperature),
    has_color: there.some(({ has_color }) => has_color),
  };
}

/** Changes how those shine that are on, or all of them if none is. */
export function shine(ids: readonly string[], wanted: Pick<Change, "level" | "temperature" | "color">): void {
  const there = (lights.get() ?? []).filter(({ id, available }) => available && ids.includes(id));
  const lit = there.filter(({ on }) => on);
  for (const light of lit.length ? lit : there) {
    if ((wanted.level != null && light.has_level) || (wanted.temperature != null && light.has_temperature) || (wanted.color && light.has_color))
      void change(light.id, wanted);
  }
}

/** Makes lights shine again as they did at a moment before. */
export async function restore(then: readonly Light[]): Promise<void> {
  await Promise.all(
    then.map(async ({ id, available, on, level, temperature, color }) => {
      const now = lights.get()?.find((light) => light.id === id);
      if (!available || !now?.available) return;
      if (now.on === on && now.level === level && now.temperature === temperature && now.color === color) return;
      const shade = color ? { color } : temperature != null ? { temperature } : {};
      const back = { ...shade, ...(level != null && { level }) };
      if (Object.keys(back).length) await change(id, back);
      // Together with the rest it would only go off, and come back in the new colour.
      if (!on) await change(id, { on: false });
    }),
  );
}

async function send(id: string): Promise<boolean> {
  let done = false;
  /** Nothing of it has happened, and more of the same would not reach it either. */
  const giveUp = (light = before.get(id)) => {
    done = false;
    waiting.delete(id);
    if (light) show(id, (known) => kept(light, known));
  };
  for (let next = waiting.get(id); next; next = waiting.get(id)) {
    waiting.delete(id);
    try {
      const light = await computer()?.ask({ type: "lights.set", light: id, ...next } as LightsSet, "light");
      done = !!light?.available;
      if (!light) {
        say((text) => text.notConnected);
        giveUp();
      } else if (!done) {
        say((text) => `${light.name}: ${text.lightAway}`);
        giveUp(light);
      } else {
        before.set(id, light);
        if (fingers) isMissed = true;
        else if (!waiting.has(id)) show(id, (known) => kept(light, known));
      }
    } catch (error) {
      giveUp();
      sayWhy(error);
    }
    await new Promise((resolve) => setTimeout(resolve, PACE));
  }
  before.delete(id);
  if (!done) setTimeout(() => void refresh().catch(() => {}));
  return done;
}
